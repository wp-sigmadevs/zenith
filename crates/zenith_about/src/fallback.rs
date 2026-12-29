//! Where a check the user started looks when GitHub's API is limited: the public release feed
//! names the versions, and a version counts only when both of its files answer. Only a strict
//! semver version is taken from the feed; every address is built from constants. An asset's body
//! is never read, and the installer still checks size, checksum, signature and version.

use std::{sync::Arc, time::Duration};

use futures::{AsyncReadExt as _, FutureExt as _, select_biased};
use gpui::BackgroundExecutor;
use http_client::{
    AsyncBody, HttpClient, HttpRequestExt as _, Method, RedirectPolicy, Request, StatusCode,
    http::header::CONTENT_LENGTH,
};
use util::ResultExt as _;

use crate::feed::{self, Arch, Outcome, Release};
use crate::install::{AssetError, get_asset};

/// Every request together.
const TIMEOUT: Duration = Duration::from_secs(15);
/// At most this many versions are looked at, highest first.
const MAX_PROBES: usize = 3;

/// What the release pages say, or `None` when they do not settle it.
pub(crate) async fn find(
    http: &Arc<dyn HttpClient>,
    version: &str,
    beta: bool,
    arch: Arch,
    current: &semver::Version,
    executor: &BackgroundExecutor,
) -> Option<Outcome> {
    select_biased! {
        found = search(http, version, beta, arch, current).fuse() => found,
        _ = executor.timer(TIMEOUT).fuse() => {
            log::warn!("update check: the release pages timed out");
            None
        }
    }
}

async fn search(
    http: &Arc<dyn HttpClient>,
    version: &str,
    beta: bool,
    arch: Arch,
    current: &semver::Version,
) -> Option<Outcome> {
    let listed = feed::atom_versions(&feed_body(http, version).await?).log_err()?;
    let newer = feed::newer(&listed, current, beta);
    let all_probed = newer.len() <= MAX_PROBES;
    for candidate in newer.into_iter().take(MAX_PROBES) {
        match published(http, version, candidate, arch).await {
            Ok(Some(release)) => return Some(feed::outcome(Some(release), current)),
            Ok(None) => {}
            Err(error) => {
                log::warn!("update check: a release could not be looked at: {error:?}");
                return None;
            }
        }
    }
    // "Up to date" must be proven: every newer version was looked at and is not published, and
    // the feed goes back to the running one.
    (all_probed && feed::reaches(&listed, current)).then_some(Outcome::UpToDate)
}

/// `GET ATOM_URL`: 200 only, no redirects, capped while it is read.
async fn feed_body(http: &Arc<dyn HttpClient>, version: &str) -> Option<Vec<u8>> {
    let request = Request::builder()
        .method(Method::GET)
        .uri(feed::ATOM_URL)
        .header("User-Agent", format!("Zenith/{version}"))
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(AsyncBody::empty())
        .log_err()?;
    let response = http.send(request).await.log_err()?;
    let status = response.status();
    if status != StatusCode::OK {
        log::warn!("update check: the release feed answered {status}");
        return None;
    }
    let mut body = Vec::new();
    response
        .into_body()
        .take(feed::MAX_BODY as u64 + 1)
        .read_to_end(&mut body)
        .await
        .log_err()?;
    Some(body)
}

/// The release, if both of its files are there; `None` when one is missing (a tag whose release
/// is still a draft). The size is the one the download announces.
async fn published(
    http: &Arc<dyn HttpClient>,
    version: &str,
    candidate: semver::Version,
    arch: Arch,
) -> Result<Option<Release>, AssetError> {
    let mut release = Release {
        version: candidate,
        dmg_size: 0,
        arch,
    };
    for url in [release.sum_url(), release.dmg_url()] {
        let response = match get_asset(http, &url, version).await {
            Ok(response) => response,
            Err(AssetError::Status(StatusCode::NOT_FOUND)) => return Ok(None),
            Err(error) => return Err(error),
        };
        // The DMG is asked for last, so its size is the one that stays.
        release.dmg_size = response
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
    }
    if feed::size_ok(release.dmg_size) {
        Ok(Some(release))
    } else {
        Err(AssetError::Refused)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui::{Entity, TestAppContext};

    use super::*;
    use crate::check::{
        Failed, UpdateState, Updater,
        tests::{
            HOUR, Net, Reply, T0, app, manual, ok, read_kvp, set_updates, start, start_on, state,
            status,
        },
    };
    use crate::install::Reason;

    const SIZE: u64 = 126568846;
    const CDN: &str = "https://release-assets.githubusercontent.com/a";

    /// The API's answer while it is limited, until T0 + 600.
    fn limited() -> Reply {
        status(
            403,
            vec![
                ("x-ratelimit-remaining", "0".into()),
                ("x-ratelimit-reset", (T0 + 600).to_string()),
            ],
        )
    }

    fn atom(versions: &[&str]) -> Reply {
        let entries: String = versions
            .iter()
            .map(|version| {
                format!(
                    "<entry><id>tag:github.com,2008:Repository/1458554794/zenith-v{version}</id></entry>"
                )
            })
            .collect();
        ok(format!("<feed>{entries}</feed>").into_bytes())
    }

    fn length(length: &str) -> Reply {
        status(200, vec![("content-length", length.into())])
    }

    fn to(location: &str) -> Reply {
        status(302, vec![("location", location.into())])
    }

    fn found(version: &str, dmg_size: u64) -> UpdateState {
        UpdateState::Available(Release {
            version: semver::Version::parse(version).unwrap(),
            dmg_size,
            arch: Arch::Aarch64,
        })
    }

    const LIMITED: UpdateState = UpdateState::Failed(Failed::Limited);
    const UP_TO_DATE: UpdateState = UpdateState::UpToDate { at: T0 };

    /// One manual check; `replies` answers what comes after the API's 403.
    fn check(
        cx: &mut TestAppContext,
        version: &'static str,
        beta: bool,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
    ) -> (Entity<Updater>, Net) {
        app(cx, false, beta, &[]);
        let (updater, net) = start(cx, version, move |n| match n {
            0 => limited(),
            n => replies(n),
        });
        manual(&updater, cx);
        (updater, net)
    }

    #[gpui::test]
    fn test_f1_a_limited_check_finds_the_release_on_the_pages(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.2.0-beta.3", true, |n| match n {
            1 => atom(&["0.2.0-beta.4", "0.2.0-beta.3"]),
            2 | 4 => to(CDN),
            3 => ok(vec![]),
            _ => length("126568846"),
        });
        assert_eq!(state(&updater, cx), found("0.2.0-beta.4", SIZE));
        assert_eq!(net.requests(), 6);
        let dmg = "https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.2.0-beta.4/\
                   Zenith-0.2.0-beta.4-aarch64.dmg";
        let sum = format!("{dmg}.sha256");
        for (n, uri) in [feed::FEED_URL, feed::ATOM_URL, &sum, CDN, dmg, CDN]
            .into_iter()
            .enumerate()
        {
            net.nth(n, |request| {
                assert_eq!(request.uri, uri);
                assert_eq!(request.redirect, Some(RedirectPolicy::NoFollow), "{uri}");
                assert_eq!(request.header("user-agent"), Some("Zenith/0.2.0-beta.3"));
            });
        }
    }

    #[gpui::test]
    fn test_f2_a_beta_is_not_looked_at_with_betas_off(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.1.0", false, |n| match n {
            1 => atom(&["0.2.0-beta.4", "0.1.0"]),
            _ => length("5"),
        });
        assert_eq!(state(&updater, cx), UP_TO_DATE);
        assert_eq!(net.requests(), 2);
    }

    #[gpui::test]
    fn test_f3_an_unpublished_tag_is_skipped(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.2.0-beta.3", true, |n| match n {
            1 => atom(&["0.2.0-beta.5", "0.2.0-beta.4", "0.2.0-beta.3"]),
            2 => status(404, vec![]),
            _ => length("126568846"),
        });
        assert_eq!(state(&updater, cx), found("0.2.0-beta.4", SIZE));
        assert_eq!(net.requests(), 5);
    }

    #[gpui::test]
    fn test_f4_only_an_unpublished_tag_is_up_to_date(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.2.0-beta.4", true, |n| match n {
            1 => atom(&["0.2.0-beta.5", "0.2.0-beta.4"]),
            _ => status(404, vec![]),
        });
        assert_eq!(state(&updater, cx), UP_TO_DATE);
        assert_eq!(net.requests(), 3);
    }

    #[gpui::test]
    fn test_f5_a_release_without_its_dmg_is_skipped(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.2.0-beta.3", true, |n| match n {
            1 => atom(&["0.2.0-beta.4", "0.2.0-beta.3"]),
            2 => length("92"),
            _ => status(404, vec![]),
        });
        assert_eq!(state(&updater, cx), UP_TO_DATE);
        assert_eq!(net.requests(), 4);
    }

    fn size_check(cx: &mut TestAppContext, size: Option<&'static str>) -> UpdateState {
        let (updater, net) = check(cx, "0.1.0", false, move |n| match (n, size) {
            (1, _) => atom(&["0.1.1", "0.1.0"]),
            (2, _) => length("92"),
            (_, Some(size)) => length(size),
            (_, None) => ok(vec![]),
        });
        assert_eq!(net.requests(), 4);
        state(&updater, cx)
    }

    #[gpui::test]
    fn test_f6_a_missing_or_absurd_size_is_refused(cx: &mut TestAppContext) {
        for size in [None, Some("0"), Some("1073741825"), Some("-5"), Some("abc")] {
            assert_eq!(size_check(cx, size), LIMITED, "{size:?}");
        }
        assert_eq!(
            size_check(cx, Some("1073741824")),
            found("0.1.1", 1073741824)
        );
    }

    #[gpui::test]
    fn test_f7_no_asset_body_is_read(cx: &mut TestAppContext) {
        let asked = Arc::new(AtomicUsize::new(0));
        let (updater, _) = check(cx, "0.1.0", false, {
            let asked = asked.clone();
            move |n| match n {
                1 => atom(&["0.1.1", "0.1.0"]),
                _ => Reply::Sized {
                    length: "126568846".into(),
                    asked: asked.clone(),
                },
            }
        });
        assert_eq!(state(&updater, cx), found("0.1.1", SIZE));
        assert_eq!(asked.load(Ordering::SeqCst), 0);
    }

    #[gpui::test]
    fn test_f8_a_feed_that_stops_short_proves_nothing(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.2.0", false, |_| {
            atom(&["0.3.0-beta.2", "0.3.0-beta.1"])
        });
        assert_eq!(state(&updater, cx), LIMITED);
        assert_eq!(net.requests(), 2);
        let (updater, net) = check(cx, "0.2.0", false, |_| ok(b"<html>login</html>".to_vec()));
        assert_eq!(state(&updater, cx), LIMITED);
        assert_eq!(net.requests(), 2);
    }

    #[gpui::test]
    fn test_f9_only_a_200_feed_is_read(cx: &mut TestAppContext) {
        for code in [301, 404, 429, 500] {
            let (updater, net) = check(cx, "0.1.0", false, move |_| Reply::Status {
                status: code,
                headers: vec![("location", "https://evil.example/".into())],
                // A feed that would say "up to date".
                body: b"<id>tag:github.com,2008:Repository/1458554794/zenith-v0.1.0</id>".to_vec(),
            });
            assert_eq!(state(&updater, cx), LIMITED, "{code}");
            assert_eq!(net.requests(), 2, "{code}");
        }
    }

    #[gpui::test]
    fn test_f10_an_endless_feed_ends(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.1.0", false, |_| Reply::EndlessBody);
        assert_eq!(state(&updater, cx), LIMITED);
        assert_eq!(net.requests(), 2);
    }

    /// One byte too many, and what fits says "up to date": it must not be read as the whole feed.
    #[gpui::test]
    fn test_f10b_a_cut_feed_proves_nothing(cx: &mut TestAppContext) {
        let feed = |size: usize| {
            let mut body =
                b"<id>tag:github.com,2008:Repository/1458554794/zenith-v0.1.0</id>".to_vec();
            body.resize(size, b' ');
            body
        };
        let (updater, _) = check(cx, "0.1.0", false, move |_| ok(feed(feed::MAX_BODY)));
        assert_eq!(state(&updater, cx), UP_TO_DATE);
        let (updater, _) = check(cx, "0.1.0", false, move |_| ok(feed(feed::MAX_BODY + 1)));
        assert_eq!(state(&updater, cx), LIMITED);
    }

    #[gpui::test]
    fn test_f11_at_most_three_versions_are_looked_at(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.1.0", false, |n| match n {
            1 => atom(&["0.1.5", "0.1.4", "0.1.3", "0.1.2", "0.1.1", "0.1.0"]),
            _ => status(404, vec![]),
        });
        assert_eq!(state(&updater, cx), LIMITED);
        assert_eq!(net.requests(), 5);
    }

    #[gpui::test]
    fn test_f12_an_asset_on_another_host_is_refused(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.1.0", false, |n| match n {
            1 => atom(&["0.1.1", "0.1.0"]),
            2 => to("https://evil.example/a"),
            _ => length("5"),
        });
        assert_eq!(state(&updater, cx), LIMITED);
        assert_eq!(net.requests(), 3);
    }

    /// GitHub's redirect says the file exists, so a 404 behind it is not "not published".
    #[gpui::test]
    fn test_f12b_a_404_from_the_download_host_proves_nothing(cx: &mut TestAppContext) {
        let (updater, net) = check(cx, "0.1.0", false, |n| match n {
            1 => atom(&["0.1.1", "0.1.0"]),
            2 => to(CDN),
            _ => status(404, vec![]),
        });
        assert_eq!(state(&updater, cx), LIMITED);
        assert_eq!(net.requests(), 4);
    }

    #[gpui::test]
    fn test_f13_the_pages_get_fifteen_seconds(cx: &mut TestAppContext) {
        let (updater, _) = check(cx, "0.1.0", false, |_| Reply::Pending);
        cx.executor().advance_clock(Duration::from_secs(14));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), UpdateState::Checking);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), LIMITED);
    }

    #[gpui::test]
    fn test_f14_cancel_and_the_beta_setting_stop_the_search(cx: &mut TestAppContext) {
        let idle = UpdateState::Idle { last: None };
        let (updater, net) = check(cx, "0.1.0", false, |_| Reply::Pending);
        updater.update(cx, |updater, cx| updater.cancel(cx));
        cx.executor().advance_clock(Duration::from_secs(16));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), idle);
        assert!(updater.read_with(cx, |updater, _| updater.task.is_none()));
        assert_eq!(net.requests(), 2);
        // The limit the API announced outlives the search.
        assert_eq!(
            updater.read_with(cx, |updater, _| updater.rate_limited_until),
            Some(T0 + 600)
        );

        let (updater, net) = check(cx, "0.1.0", false, |_| Reply::Pending);
        set_updates(cx, false, true);
        cx.executor().advance_clock(Duration::from_secs(16));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), idle);
        assert!(updater.read_with(cx, |updater, _| updater.task.is_none()));
        assert_eq!(net.requests(), 2);
    }

    #[gpui::test]
    fn test_f15_a_background_check_does_not_ask_the_pages(cx: &mut TestAppContext) {
        app(cx, true, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| limited());
        cx.executor().advance_clock(Duration::from_secs(61));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
        assert_eq!(state(&updater, cx), UpdateState::Idle { last: None });
    }

    #[gpui::test]
    fn test_f16_nor_does_the_one_after_a_limited_manual_check(cx: &mut TestAppContext) {
        app(cx, true, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |n| match n {
            1 => status(500, vec![]),
            _ => limited(),
        });
        manual(&updater, cx);
        assert_eq!(net.requests(), 2);
        cx.executor()
            .advance_clock(HOUR * 4 + Duration::from_secs(60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 3);
    }

    #[gpui::test]
    fn test_f17_the_stored_pick_stays_the_api_s(cx: &mut TestAppContext) {
        const ETAG: &str = r#""abc""#;
        let stored = feed::cache_json(
            &Release {
                version: semver::Version::new(0, 1, 1),
                dmg_size: 48123456,
                arch: Arch::Aarch64,
            },
            false,
        );
        app(
            cx,
            false,
            false,
            &[
                ("zenith-updates-etag", ETAG.into()),
                ("zenith-updates-latest", stored.clone()),
            ],
        );
        let (updater, net) = start(cx, "0.1.0", |n| match n {
            0 => limited(),
            1 => atom(&["0.1.2", "0.1.1", "0.1.0"]),
            4 => status(304, vec![]),
            _ => length("126568846"),
        });
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), found("0.1.2", SIZE));
        assert_eq!(read_kvp(cx, "zenith-updates-etag").as_deref(), Some(ETAG));
        assert_eq!(read_kvp(cx, "zenith-updates-latest"), Some(stored));
        assert_eq!(
            read_kvp(cx, "zenith-updates-last-check"),
            Some(T0.to_string())
        );
        assert_eq!(
            updater.read_with(cx, |updater, _| updater.rate_limited_until),
            Some(T0 + 600)
        );
        manual(&updater, cx);
        net.nth(4, |request| {
            assert_eq!(request.header("if-none-match"), Some(ETAG));
        });
        assert_eq!(state(&updater, cx), found("0.1.1", 48123456));
    }

    #[gpui::test]
    fn test_f18_a_blocked_request_does_not_ask_the_pages(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| status(403, vec![]));
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Blocked));
        assert_eq!(net.requests(), 1);
    }

    #[gpui::test]
    async fn test_f19_the_installer_holds_the_download_to_the_announced_size(
        cx: &mut TestAppContext,
    ) {
        use crate::install::tests::{Fake, Setup, sum_for};
        let body = b"zenith!";
        let (updater, _) = check(cx, "0.1.0", false, move |n| match n {
            1 => atom(&["0.1.1", "0.1.0"]),
            2 | 3 => length("6"),
            4 => ok(sum_for(body, "0.1.1")),
            _ => ok(body.to_vec()),
        });
        assert_eq!(state(&updater, cx), found("0.1.1", 6));
        updater.update(cx, |updater, cx| {
            updater.use_runner(Fake::with(Setup::default()), None);
            updater.install_available(cx);
        });
        cx.run_until_parked();
        let UpdateState::InstallFailed { reason, .. } = state(&updater, cx) else {
            panic!("expected InstallFailed");
        };
        assert_eq!(reason, Reason::TooLarge);
    }

    #[gpui::test]
    fn test_u9_the_pages_are_asked_for_this_processor_s_file(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start_on(Arch::X86_64, cx, "0.2.0", |n| match n {
            0 => limited(),
            1 => atom(&["0.3.0", "0.2.0"]),
            _ => status(404, vec![]),
        });
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), UP_TO_DATE);
        assert_eq!(net.requests(), 3);
        net.nth(2, |request| {
            assert_eq!(
                request.uri,
                "https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.3.0/Zenith-0.3.0-x86_64.dmg.sha256"
            );
        });
        for n in 0..net.requests() {
            net.nth(n, |request| assert!(!request.uri.contains("aarch64")));
        }
    }
}
