//! UI-13 chunk 13.2: pure parsers for the GitHub release feed and the `.sha256` file.
//! No network and no UI. Every input here is untrusted: nothing may panic, and download
//! URLs are always built from constants, never taken from the JSON.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

pub const FEED_URL: &str = "https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=20";
/// The public feed of the release pages: versions only, and not counted by the API's limit.
pub const ATOM_URL: &str = "https://github.com/wp-sigmadevs/zenith/releases.atom";
pub const RELEASES_PAGE: &str = "https://github.com/wp-sigmadevs/zenith/releases";
pub const MAX_BODY: usize = 2 * 1024 * 1024;
pub const MAX_DMG: u64 = 1024 * 1024 * 1024;
pub const MAX_SUM: usize = 256;

const TAG_PREFIX: &str = "zenith-v";
/// The start of a release's id in the feed. Text in the feed escapes `<`, and the number is our
/// repository's, so release notes and other repositories cannot forge one.
const ATOM_ID: &str = "<id>tag:github.com,2008:Repository/1458554794/zenith-v";
/// The longest version read from the feed, in bytes.
const MAX_VERSION: usize = 64;

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    size: u64,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

/// A Mac processor a release has a file for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    Aarch64,
    X86_64,
}

impl Arch {
    /// The name in the release's file names.
    pub fn name(self) -> &'static str {
        match self {
            Arch::Aarch64 => "aarch64",
            Arch::X86_64 => "x86_64",
        }
    }

    /// The processor of the Mac this runs on, not only of this build.
    pub(crate) fn of_this_mac() -> Self {
        native(cfg!(target_arch = "aarch64"), translated())
    }
}

/// An arm build runs on arm only; an Intel build under Rosetta is on an arm Mac too.
fn native(built_for_arm: bool, translated: bool) -> Arch {
    if built_for_arm || translated {
        Arch::Aarch64
    } else {
        Arch::X86_64
    }
}

/// Whether this process runs under Rosetta. Any error means no.
#[cfg(target_os = "macos")]
fn translated() -> bool {
    let mut value: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: the name is NUL-terminated, `value` and `size` live across the call, `size` is the
    // size of `value`, and a null `newp` of length 0 sets nothing.
    let status = unsafe {
        libc::sysctlbyname(
            c"sysctl.proc_translated".as_ptr(),
            (&raw mut value).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    status == 0 && value == 1
}

#[cfg(not(target_os = "macos"))]
fn translated() -> bool {
    false
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: semver::Version,
    pub dmg_size: u64,
    /// The processor the file is for.
    pub arch: Arch,
}

impl Release {
    pub fn tag(&self) -> String {
        format!("{TAG_PREFIX}{}", self.version)
    }

    pub fn dmg_name(&self) -> String {
        format!("Zenith-{}-{}.dmg", self.version, self.arch.name())
    }

    pub fn dmg_url(&self) -> String {
        format!(
            "{RELEASES_PAGE}/download/{}/{}",
            self.tag(),
            self.dmg_name()
        )
    }

    pub fn sum_url(&self) -> String {
        format!("{}.sha256", self.dmg_url())
    }

    pub fn notes_url(&self) -> String {
        notes_url(&self.version)
    }
}

/// The GitHub page of a version.
pub fn notes_url(version: &semver::Version) -> String {
    format!("{RELEASES_PAGE}/tag/{TAG_PREFIX}{version}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    Available(Release),
}

/// `body` is untrusted. Never panics; unknown fields are ignored and bad entries skipped.
/// Returns the highest eligible release with a file for `arch`. [`outcome`] does the comparison
/// with the running version, so a cached pick can be re-compared later.
pub fn pick(body: &[u8], beta: bool, arch: Arch) -> Result<Option<Release>> {
    if body.len() > MAX_BODY {
        bail!("release feed is larger than {MAX_BODY} bytes");
    }
    let entries: Vec<serde_json::Value> = serde_json::from_slice(body)?;
    let mut best: Option<Release> = None;
    for entry in entries {
        let Ok(raw) = serde_json::from_value::<RawRelease>(entry) else {
            continue;
        };
        let Some(release) = candidate(raw, beta, arch) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| release.version > b.version) {
            best = Some(release);
        }
    }
    Ok(best)
}

fn candidate(raw: RawRelease, beta: bool, arch: Arch) -> Option<Release> {
    if raw.draft {
        return None;
    }
    let version = semver::Version::parse(raw.tag_name.strip_prefix(TAG_PREFIX)?).ok()?;
    if !eligible(&version, beta) {
        return None;
    }
    let release = Release {
        version,
        dmg_size: 0,
        arch,
    };
    let dmg_name = release.dmg_name();
    let sum_name = format!("{dmg_name}.sha256");
    let mut dmgs = raw.assets.iter().filter(|a| a.name == dmg_name);
    let dmg = dmgs.next()?;
    // Two DMG assets with one name are ambiguous: skip the release.
    if dmgs.next().is_some() || !size_ok(dmg.size) {
        return None;
    }
    if !raw.assets.iter().any(|a| a.name == sum_name) {
        return None;
    }
    Some(Release {
        dmg_size: dmg.size,
        ..release
    })
}

/// The rules for a version, shared by [`pick`] and [`parse_cached`]: no build metadata, and a
/// pre-release only with `beta`.
fn eligible(version: &semver::Version, beta: bool) -> bool {
    version.build.is_empty() && (beta || version.pre.is_empty())
}

pub(crate) fn size_ok(size: u64) -> bool {
    (1..=MAX_DMG).contains(&size)
}

/// `Available` iff `best` is strictly newer than `current` (full semver ordering).
pub fn outcome(best: Option<Release>, current: &semver::Version) -> Outcome {
    match best {
        Some(release) if release.version > *current => Outcome::Available(release),
        _ => Outcome::UpToDate,
    }
}

/// The release versions the public feed names, in its order. `body` is untrusted: anything that
/// is not a strict semver version is skipped.
pub fn atom_versions(body: &[u8]) -> Result<Vec<semver::Version>> {
    if body.len() > MAX_BODY {
        bail!("release feed is larger than {MAX_BODY} bytes");
    }
    Ok(std::str::from_utf8(body)?
        .split(ATOM_ID)
        .skip(1)
        .filter_map(|rest| {
            let (version, _) = rest.split_once("</id>")?;
            (version.len() <= MAX_VERSION).then(|| semver::Version::parse(version).ok())?
        })
        .collect())
}

/// The listed versions `current` may update to, highest first, each once.
pub fn newer(
    listed: &[semver::Version],
    current: &semver::Version,
    beta: bool,
) -> Vec<semver::Version> {
    let mut newer: Vec<_> = listed
        .iter()
        .filter(|version| *version > current && eligible(version, beta))
        .cloned()
        .collect();
    newer.sort_unstable_by(|a, b| b.cmp(a));
    newer.dedup();
    newer
}

/// Whether the list goes back to `current` or before it. The feed is newest first, so nothing
/// newer is missing then, as long as versions are published in ascending order (no backports).
pub fn reaches(listed: &[semver::Version], current: &semver::Version) -> bool {
    listed.iter().any(|version| version <= current)
}

/// Parses `shasum -a 256` output for exactly `expected_name`: `<64 lowercase hex>  <name>` with
/// at most one trailing `\n`, nothing else. Returns the 32-byte digest.
pub fn parse_sum(body: &[u8], expected_name: &str) -> Result<[u8; 32]> {
    if body.len() > MAX_SUM || !body.is_ascii() {
        bail!("checksum file is too long or not ASCII");
    }
    let text = std::str::from_utf8(body)?;
    let line = text.strip_suffix('\n').unwrap_or(text);
    let (Some(hex), Some(sep), Some(name)) = (line.get(..64), line.get(64..66), line.get(66..))
    else {
        bail!("checksum file is too short");
    };
    if sep != "  " || name != expected_name {
        bail!("checksum file does not name {expected_name}");
    }
    let mut digest = [0u8; 32];
    for (byte, pair) in digest.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let [hi, lo] = pair else {
            bail!("odd hex length");
        };
        *byte = nibble(*hi)? << 4 | nibble(*lo)?;
    }
    Ok(digest)
}

fn nibble(c: u8) -> Result<u8> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        _ => bail!("checksum is not lowercase hex"),
    }
}

#[derive(Serialize, Deserialize)]
struct Cached {
    version: String,
    dmg_size: u64,
    beta: bool,
    /// Left out for aarch64: every release before this field was for Apple Silicon.
    #[serde(default = "aarch64_name", skip_serializing_if = "is_aarch64_name")]
    arch: String,
}

fn aarch64_name() -> String {
    Arch::Aarch64.name().to_string()
}

fn is_aarch64_name(name: &str) -> bool {
    name == Arch::Aarch64.name()
}

/// What `zenith-updates-latest` stores: `{"version":"0.1.1","dmg_size":48123456,"beta":false}`,
/// plus `"arch":"x86_64"` for the Intel file. No `arch` means aarch64. `beta` and `arch` are what
/// the pick was made under.
pub fn cache_json(release: &Release, beta: bool) -> String {
    serde_json::to_string(&Cached {
        version: release.version.to_string(),
        dmg_size: release.dmg_size,
        beta,
        arch: release.arch.name().to_string(),
    })
    .unwrap_or_default()
}

/// Reads [`cache_json`] back under the same rules as [`pick`]: no build metadata, a pre-release
/// only with `beta`, a DMG size in `1..=MAX_DMG`, and the same `beta` and `arch` it was made
/// under. The store is not trusted either.
pub fn parse_cached(json: &str, beta: bool, arch: Arch) -> Option<Release> {
    if json.len() > MAX_SUM {
        return None;
    }
    let cached: Cached = serde_json::from_str(json).ok()?;
    // A pick made under the other setting says nothing about this one: the feed answer behind
    // its ETag was filtered differently. And the size belongs to one processor's file.
    if cached.beta != beta || cached.arch != arch.name() {
        return None;
    }
    let version = semver::Version::parse(&cached.version).ok()?;
    (eligible(&version, beta) && size_ok(cached.dmg_size)).then_some(Release {
        version,
        dmg_size: cached.dmg_size,
        arch,
    })
}

/// Decimal megabytes, rounded to the nearest, at least "1 MB".
pub fn size_label(bytes: u64) -> String {
    let mb = bytes / 1_000_000 + u64::from(bytes % 1_000_000 >= 500_000);
    format!("{} MB", mb.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    /// The asset pair for version `ver`: DMG 48123456 bytes, checksum 92 bytes.
    fn a2(ver: &str) -> String {
        format!(
            r#"[{{"name":"Zenith-{ver}-aarch64.dmg","size":48123456}},{{"name":"Zenith-{ver}-aarch64.dmg.sha256","size":92}}]"#
        )
    }

    fn rel(tag: &str, assets: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","assets":{assets}}}"#)
    }

    fn feed(entries: &[String]) -> String {
        format!("[{}]", entries.join(","))
    }

    fn run(current: &str, beta: bool, body: &str) -> Outcome {
        let current = v(current);
        let best = pick(body.as_bytes(), beta, Arch::Aarch64).expect("feed should parse");
        outcome(best, &current)
    }

    fn available(version: &str) -> Outcome {
        Outcome::Available(Release {
            version: v(version),
            dmg_size: 48123456,
            arch: Arch::Aarch64,
        })
    }

    #[test]
    fn test_cached_pick_roundtrips() {
        let release = Release {
            version: v("0.1.1"),
            dmg_size: 48123456,
            arch: Arch::Aarch64,
        };
        assert_eq!(
            cache_json(&release, false),
            r#"{"version":"0.1.1","dmg_size":48123456,"beta":false}"#
        );
        assert_eq!(
            parse_cached(&cache_json(&release, false), false, Arch::Aarch64),
            Some(release)
        );
    }

    #[test]
    fn test_cached_pick_is_revalidated_like_pick() {
        // The stored flag is the setting it was made under, so it matches `beta` here.
        let json = |version: &str, size: u64, beta: bool| {
            format!(r#"{{"version":"{version}","dmg_size":{size},"beta":{beta}}}"#)
        };
        // A pre-release only counts with beta on.
        assert_eq!(
            parse_cached(&json("0.2.0-beta.1", 5, false), false, Arch::Aarch64),
            None
        );
        assert!(parse_cached(&json("0.2.0-beta.1", 5, true), true, Arch::Aarch64).is_some());
        // Build metadata, a bad size, a bad version and junk never count.
        assert_eq!(
            parse_cached(&json("0.2.0+build.1", 5, true), true, Arch::Aarch64),
            None
        );
        assert_eq!(
            parse_cached(&json("0.2.0", 0, true), true, Arch::Aarch64),
            None
        );
        assert_eq!(
            parse_cached(&json("0.2.0", MAX_DMG + 1, true), true, Arch::Aarch64),
            None
        );
        assert!(parse_cached(&json("0.2.0", MAX_DMG, true), true, Arch::Aarch64).is_some());
        assert_eq!(
            parse_cached(&json("zenith-v0.2.0", 5, true), true, Arch::Aarch64),
            None
        );
        assert_eq!(parse_cached("not json", true, Arch::Aarch64), None);
        assert_eq!(
            parse_cached(&"x".repeat(MAX_SUM + 1), true, Arch::Aarch64),
            None
        );
    }

    #[test]
    fn test_cached_pick_made_under_another_beta_setting_is_dropped() {
        let stable = Release {
            version: v("0.1.1"),
            dmg_size: 5,
            arch: Arch::Aarch64,
        };
        // A stable pick is still eligible with beta on, but the feed answer behind its ETag was
        // filtered for stable only: it may hide a newer beta.
        assert_eq!(
            parse_cached(&cache_json(&stable, false), true, Arch::Aarch64),
            None
        );
        assert_eq!(
            parse_cached(&cache_json(&stable, true), false, Arch::Aarch64),
            None
        );
        // A cache written before the flag existed is not trusted either.
        assert_eq!(
            parse_cached(r#"{"version":"0.1.1","dmg_size":5}"#, false, Arch::Aarch64),
            None
        );
    }

    #[test]
    fn test_1_newer_stable_is_available() {
        let body = feed(&[rel("zenith-v0.1.1", &a2("0.1.1"))]);
        let got = run("0.1.0", false, &body);
        assert_eq!(got, available("0.1.1"));
        let Outcome::Available(release) = got else {
            panic!("expected Available");
        };
        assert_eq!(release.dmg_size, 48123456);
        assert_eq!(
            release.dmg_url(),
            "https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.1.1/Zenith-0.1.1-aarch64.dmg"
        );
        assert_eq!(
            release.sum_url(),
            "https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.1.1/Zenith-0.1.1-aarch64.dmg.sha256"
        );
        assert_eq!(
            release.notes_url(),
            "https://github.com/wp-sigmadevs/zenith/releases/tag/zenith-v0.1.1"
        );
        assert_eq!(release.tag(), "zenith-v0.1.1");
        assert_eq!(release.dmg_name(), "Zenith-0.1.1-aarch64.dmg");
        assert_eq!(size_label(48123456), "48 MB");
    }

    #[test]
    fn test_2_same_version_is_up_to_date() {
        let body = feed(&[rel("zenith-v0.1.1", &a2("0.1.1"))]);
        assert_eq!(run("0.1.1", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_3_downgrade_is_never_offered() {
        let body = feed(&[rel("zenith-v0.1.1", &a2("0.1.1"))]);
        assert_eq!(run("0.1.2", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_4_prerelease_ignored_without_beta() {
        let body = feed(&[rel("zenith-v0.2.0-beta.1", &a2("0.2.0-beta.1"))]);
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_5_beta_picks_highest_including_prerelease() {
        let body = feed(&[
            rel("zenith-v0.2.0-beta.1", &a2("0.2.0-beta.1")),
            rel("zenith-v0.1.1", &a2("0.1.1")),
        ]);
        assert_eq!(run("0.1.0", true, &body), available("0.2.0-beta.1"));
    }

    #[test]
    fn test_6_full_semver_prerelease_ordering() {
        let body = feed(&[rel("zenith-v0.1.0-alpha.2", &a2("0.1.0-alpha.2"))]);
        assert_eq!(
            run("0.1.0-alpha.1", true, &body),
            available("0.1.0-alpha.2")
        );
    }

    #[test]
    fn test_7_draft_is_skipped() {
        let body = format!(
            r#"[{{"tag_name":"zenith-v0.9.0","draft":true,"assets":{}}}]"#,
            a2("0.9.0")
        );
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_8_bad_tags_are_skipped() {
        let body = feed(&[
            rel("v0.200.0", &a2("0.200.0")),
            rel("zenith-vbad", &a2("bad")),
            // Skipped only because the asset names do not match; `test_h2` pins the build rule.
            rel("zenith-v0.2.0+build.1", &a2("0.2.0")),
        ]);
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
        assert_eq!(run("0.1.0", true, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_9_missing_sha256_asset_is_skipped() {
        let assets = r#"[{"name":"Zenith-0.2.0-aarch64.dmg","size":48123456}]"#;
        let body = feed(&[rel("zenith-v0.2.0", assets)]);
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_10_assets_for_another_version_are_skipped() {
        let body = feed(&[rel("zenith-v0.2.0", &a2("0.2.1"))]);
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_11_dmg_size_out_of_range_is_skipped() {
        for size in [0, MAX_DMG + 1] {
            let assets = format!(
                r#"[{{"name":"Zenith-0.2.0-aarch64.dmg","size":{size}}},{{"name":"Zenith-0.2.0-aarch64.dmg.sha256","size":92}}]"#
            );
            let body = feed(&[rel("zenith-v0.2.0", &assets)]);
            assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate, "size {size}");
        }
    }

    #[test]
    fn test_11b_dmg_size_bounds_are_inclusive() {
        for size in [1, MAX_DMG] {
            let assets = format!(
                r#"[{{"name":"Zenith-0.2.0-aarch64.dmg","size":{size}}},{{"name":"Zenith-0.2.0-aarch64.dmg.sha256","size":92}}]"#
            );
            let body = feed(&[rel("zenith-v0.2.0", &assets)]);
            let best = pick(body.as_bytes(), false, Arch::Aarch64).expect("parses");
            assert_eq!(
                best,
                Some(Release {
                    version: v("0.2.0"),
                    dmg_size: size,
                    arch: Arch::Aarch64,
                }),
                "size {size}"
            );
        }
    }

    #[test]
    fn test_12_github_prerelease_flag_is_ignored() {
        let body = format!(
            r#"[{{"tag_name":"zenith-v0.1.1","prerelease":true,"assets":{}}}]"#,
            a2("0.1.1")
        );
        assert_eq!(run("0.1.0", false, &body), available("0.1.1"));
    }

    #[test]
    fn test_13_bad_bodies() {
        // Valid JSON, so only the size cap can make it fail.
        let mut huge = b"[]".to_vec();
        huge.resize(MAX_BODY + 1, b' ');
        assert!(pick(&huge, false, Arch::Aarch64).is_err());
        assert!(
            pick(
                br#"{"message":"API rate limit exceeded"}"#,
                false,
                Arch::Aarch64
            )
            .is_err()
        );
        assert!(pick(b"not json", false, Arch::Aarch64).is_err());
        assert_eq!(run("0.1.0", false, "[]"), Outcome::UpToDate);
    }

    #[test]
    fn test_13b_body_cap_is_inclusive() {
        let mut body = b"[]".to_vec();
        body.resize(MAX_BODY, b' ');
        assert_eq!(pick(&body, false, Arch::Aarch64).expect("at the cap"), None);
    }

    #[test]
    fn test_14_highest_of_twenty_wins() {
        let entries: Vec<String> = (0..20)
            .map(|i| {
                let ver = if i == 9 {
                    "0.3.0".to_string()
                } else {
                    format!("0.1.{}", i + 1)
                };
                rel(&format!("zenith-v{ver}"), &a2(&ver))
            })
            .collect();
        assert_eq!(run("0.1.0", false, &feed(&entries)), available("0.3.0"));
    }

    #[test]
    fn test_15_parse_sum_valid() {
        let hex = "0123456789abcdef".repeat(4);
        let name = "Zenith-0.1.1-aarch64.dmg";
        let got = parse_sum(format!("{hex}  {name}\n").as_bytes(), name).expect("valid");
        let mut want = [0u8; 32];
        for (i, b) in want.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
        }
        assert_eq!(got, want);
        assert_eq!(&got[..4], &[0x01, 0x23, 0x45, 0x67]);
        // The trailing newline is optional.
        assert_eq!(
            parse_sum(format!("{hex}  {name}").as_bytes(), name).expect("no newline"),
            want
        );
    }

    #[test]
    fn test_16_parse_sum_rejects_malformed() {
        let hex = "0123456789abcdef".repeat(4);
        let name = "Zenith-0.1.1-aarch64.dmg";
        let cases: Vec<(&str, Vec<u8>)> = vec![
            (
                "uppercase hex",
                format!("{}  {name}\n", hex.to_uppercase()).into_bytes(),
            ),
            ("63 hex", format!("{}  {name}\n", &hex[..63]).into_bytes()),
            ("65 hex", format!("{hex}0  {name}\n").into_bytes()),
            ("one space", format!("{hex} {name}\n").into_bytes()),
            (
                "star binary marker",
                format!("{hex} *{name}\n").into_bytes(),
            ),
            (
                "other file name",
                format!("{hex}  Zenith-0.1.2-aarch64.dmg\n").into_bytes(),
            ),
            (
                "two lines",
                format!("{hex}  {name}\n{hex}  {name}\n").into_bytes(),
            ),
            ("257 bytes", {
                let mut b = format!("{hex}  {name}\n").into_bytes();
                b.resize(MAX_SUM + 1, b' ');
                b
            }),
            ("crlf", format!("{hex}  {name}\r\n").into_bytes()),
            ("trailing space", format!("{hex}  {name} \n").into_bytes()),
            (
                "two trailing newlines",
                format!("{hex}  {name}\n\n").into_bytes(),
            ),
            ("leading space", format!(" {hex}  {name}\n").into_bytes()),
            (
                "non-hex char",
                format!("{}g  {name}\n", &hex[..63]).into_bytes(),
            ),
            (
                "plus sign in hex",
                format!("+{}  {name}\n", &hex[..63]).into_bytes(),
            ),
            ("empty", Vec::new()),
            ("only newline", b"\n".to_vec()),
            ("non-utf8", {
                let mut b = format!("{hex}  {name}\n").into_bytes();
                b[10] = 0xff;
                b
            }),
            (
                "non-ascii utf8 name",
                format!("{hex}  Zenith-0.1.1-aarch64.dmgé\n").into_bytes(),
            ),
        ];
        for (label, body) in cases {
            assert!(parse_sum(&body, name).is_err(), "{label} must be rejected");
        }
    }

    #[test]
    fn test_16b_parse_sum_exactly_max_sum_is_not_too_long() {
        // 64 + 2 + 190-char name + "\n" = 257 is too long; 256 total must still parse.
        let hex = "ab".repeat(32);
        let name = "n".repeat(MAX_SUM - 64 - 2 - 1);
        let body = format!("{hex}  {name}\n");
        assert_eq!(body.len(), MAX_SUM);
        assert!(parse_sum(body.as_bytes(), &name).is_ok());
    }

    #[test]
    fn test_17_size_label() {
        assert_eq!(size_label(0), "1 MB");
        assert_eq!(size_label(1), "1 MB");
        assert_eq!(size_label(1_499_999), "1 MB");
        assert_eq!(size_label(1_500_000), "2 MB");
        assert_eq!(size_label(48_123_456), "48 MB");
        assert_eq!(size_label(48_500_000), "49 MB");
        assert_eq!(size_label(u64::MAX), "18446744073710 MB");
    }

    #[test]
    fn test_18_prerelease_numbers_compare_numerically() {
        let body = feed(&[rel("zenith-v0.1.0-alpha.10", &a2("0.1.0-alpha.10"))]);
        assert_eq!(
            run("0.1.0-alpha.9", true, &body),
            available("0.1.0-alpha.10")
        );
    }

    #[test]
    fn test_19_stable_release_upgrades_a_prerelease_without_beta() {
        let body = feed(&[rel("zenith-v0.1.0", &a2("0.1.0"))]);
        assert_eq!(run("0.1.0-alpha.3", false, &body), available("0.1.0"));
    }

    #[test]
    fn test_20_stable_beats_its_own_beta() {
        let body = feed(&[
            rel("zenith-v0.2.0-beta.1", &a2("0.2.0-beta.1")),
            rel("zenith-v0.2.0", &a2("0.2.0")),
        ]);
        let best = pick(body.as_bytes(), true, Arch::Aarch64).expect("parses");
        assert_eq!(best.map(|r| r.version), Some(v("0.2.0")));
    }

    // Hostile input.

    #[test]
    fn test_h1_non_array_json_is_err() {
        for body in ["{}", "null", "42", r#""zenith-v0.2.0""#, "true"] {
            assert!(
                pick(body.as_bytes(), true, Arch::Aarch64).is_err(),
                "{body}"
            );
        }
    }

    #[test]
    fn test_h2_tag_with_build_metadata_is_rejected() {
        let body = feed(&[rel("zenith-v0.1.1+x", &a2("0.1.1"))]);
        assert_eq!(run("0.1.0", true, &body), Outcome::UpToDate);
        let body = feed(&[rel("zenith-v0.1.1+x", &a2("0.1.1+x"))]);
        assert_eq!(run("0.1.0", true, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_h3_tag_with_path_chars_is_rejected() {
        for tag in [
            "zenith-v0.1.1/../x",
            "zenith-v0.1.1/x",
            "zenith-v../0.1.1",
            "zenith-v0.1.1\\x",
            "zenith-v0.1.1 ",
            " zenith-v0.1.1",
            "zenith-v0.1.1\n",
            "zenith-v0.1.1?x=1",
            "zenith-v",
            "",
        ] {
            let escaped = serde_json::to_string(tag).expect("string serialises");
            let body = format!(r#"[{{"tag_name":{escaped},"assets":{}}}]"#, a2("0.1.1"));
            assert_eq!(run("0.1.0", true, &body), Outcome::UpToDate, "{tag:?}");
        }
    }

    #[test]
    fn test_h4_asset_name_lookalikes_are_rejected() {
        let lookalikes = [
            "zenith-0.1.1-aarch64.dmg",
            "Zenith-0.1.1-aarch64.DMG",
            "Zenith-0.1.1-x86_64.dmg",
            "Zenith-0.1.1-aarch64.dmg ",
            " Zenith-0.1.1-aarch64.dmg",
            "x/Zenith-0.1.1-aarch64.dmg",
            "Zenith-0.1.1-aarch64.dmg.zip",
        ];
        for name in lookalikes {
            let assets = format!(
                r#"[{{"name":"{name}","size":48123456}},{{"name":"Zenith-0.1.1-aarch64.dmg.sha256","size":92}}]"#
            );
            let body = feed(&[rel("zenith-v0.1.1", &assets)]);
            assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate, "{name:?}");
        }
        let assets = r#"[{"name":"Zenith-0.1.1-aarch64.dmg","size":48123456},{"name":"Zenith-0.1.1-aarch64.dmg.sha256.txt","size":92}]"#;
        let body = feed(&[rel("zenith-v0.1.1", assets)]);
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_h5_duplicate_dmg_assets_are_ambiguous() {
        let assets = r#"[{"name":"Zenith-0.1.1-aarch64.dmg","size":10},{"name":"Zenith-0.1.1-aarch64.dmg","size":20},{"name":"Zenith-0.1.1-aarch64.dmg.sha256","size":92}]"#;
        let body = feed(&[rel("zenith-v0.1.1", assets)]);
        assert_eq!(run("0.1.0", false, &body), Outcome::UpToDate);
    }

    #[test]
    fn test_h6_duplicate_sha_assets_are_harmless() {
        let assets = r#"[{"name":"Zenith-0.1.1-aarch64.dmg","size":48123456},{"name":"Zenith-0.1.1-aarch64.dmg.sha256","size":92},{"name":"Zenith-0.1.1-aarch64.dmg.sha256","size":93}]"#;
        let body = feed(&[rel("zenith-v0.1.1", assets)]);
        assert_eq!(run("0.1.0", false, &body), available("0.1.1"));
    }

    #[test]
    fn test_h7_malformed_entries_are_skipped_not_fatal() {
        let good = rel("zenith-v0.1.1", &a2("0.1.1"));
        let body = format!(
            r#"[null,42,"x",[],{{}},{{"tag_name":5}},{{"tag_name":"zenith-v0.9.0","assets":"nope"}},{{"tag_name":"zenith-v0.8.0","assets":[{{"name":"a","size":-1}}]}},{{"tag_name":"zenith-v0.7.0","draft":"yes"}},{good}]"#
        );
        assert_eq!(run("0.1.0", false, &body), available("0.1.1"));
    }

    #[test]
    fn test_h8_unknown_fields_are_ignored_and_urls_never_come_from_json() {
        let assets = r#"[{"name":"Zenith-0.1.1-aarch64.dmg","size":48123456,"browser_download_url":"https://evil.example/x.dmg"},{"name":"Zenith-0.1.1-aarch64.dmg.sha256","size":92,"browser_download_url":"https://evil.example/x.sha256"}]"#;
        let body = format!(
            r#"[{{"tag_name":"zenith-v0.1.1","html_url":"https://evil.example/","url":"https://evil.example/","assets":{assets}}}]"#
        );
        let Outcome::Available(release) = run("0.1.0", false, &body) else {
            panic!("expected Available");
        };
        for url in [release.dmg_url(), release.sum_url(), release.notes_url()] {
            assert!(url.starts_with("https://github.com/wp-sigmadevs/zenith/releases/"));
            assert!(!url.contains("evil"));
        }
    }

    #[test]
    fn test_h9_equal_versions_in_feed_and_highest_wins_regardless_of_order() {
        let a = rel("zenith-v0.1.1", &a2("0.1.1"));
        let b = rel("zenith-v0.2.0", &a2("0.2.0"));
        assert_eq!(
            run("0.1.0", false, &feed(&[a.clone(), b.clone()])),
            available("0.2.0")
        );
        assert_eq!(run("0.1.0", false, &feed(&[b, a])), available("0.2.0"));
    }

    #[test]
    fn test_h10_deeply_nested_json_does_not_panic() {
        let body = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
        // With serde_json's recursion limit this is Err; with `unbounded_depth` enabled by some
        // other crate it parses and the nested array is skipped as a bad entry. Both are fine.
        let got = pick(body.as_bytes(), false, Arch::Aarch64);
        assert!(matches!(got, Ok(None) | Err(_)), "{got:?}");
    }

    #[test]
    fn test_h11_non_utf8_body_is_err() {
        assert!(pick(&[b'[', 0xff, 0xfe, b']'], false, Arch::Aarch64).is_err());
    }

    #[test]
    fn test_h12_outcome_none_is_up_to_date() {
        assert_eq!(outcome(None, &v("0.1.0")), Outcome::UpToDate);
    }

    // ---- The public feed (B5-2) ----

    fn entry(version: &str) -> String {
        // Written out, not from `ATOM_ID`: the constant itself is under test.
        format!(
            "<entry><id>tag:github.com,2008:Repository/1458554794/zenith-v{version}</id></entry>"
        )
    }

    fn versions(list: &[&str]) -> Vec<semver::Version> {
        list.iter()
            .map(|version| semver::Version::parse(version).expect("a version"))
            .collect()
    }

    fn atom(body: &str) -> Vec<String> {
        atom_versions(body.as_bytes())
            .expect("a feed")
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn test_a1_atom_versions_in_feed_order() {
        let listed = [
            "0.2.0-beta.4",
            "0.2.0-beta.3",
            "0.2.0-beta.2",
            "0.2.0-beta.1",
            "0.1.0-alpha.1",
        ];
        let body = format!(
            "<feed><id>tag:github.com,2008:{RELEASES_PAGE}</id>{}<entry><id>tag:github.com,2008:\
             Repository/1458554794/docs-final</id><content>&lt;id&gt;tag:github.com,2008:\
             Repository/1458554794/zenith-v9.9.9&lt;/id&gt;</content></entry></feed>",
            listed.map(entry).concat()
        );
        assert_eq!(atom(&body), listed);
    }

    #[test]
    fn test_a2_atom_ignores_another_repository() {
        let body = "<id>tag:github.com,2008:Repository/340547520/zenith-v9.9.9</id>";
        assert!(atom(body).is_empty());
    }

    #[test]
    fn test_a3_atom_skips_versions_that_are_not_strict_semver() {
        for bad in [
            "../x",
            "0.1.1/../x",
            "9.9.9%2Fx",
            " 0.1.1",
            "0.1.1 ",
            "v1",
            "",
        ] {
            assert!(atom(&entry(bad)).is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn test_a4_atom_needs_the_closing_tag() {
        assert!(atom(&format!("{ATOM_ID}9.9.9")).is_empty());
    }

    #[test]
    fn test_a5_atom_version_length_cap_is_inclusive() {
        let version = |count| format!("1.0.0-{}", "a".repeat(count));
        assert_eq!(atom(&entry(&version(58))), [version(58)]);
        assert!(atom(&entry(&version(59))).is_empty());
    }

    #[test]
    fn test_a6_atom_body_cap_is_inclusive() {
        assert!(atom_versions(&vec![b' '; MAX_BODY]).is_ok_and(|list| list.is_empty()));
        assert!(atom_versions(&vec![b' '; MAX_BODY + 1]).is_err());
    }

    #[test]
    fn test_a7_atom_must_be_utf8() {
        assert!(atom_versions(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn test_a8_atom_other_bodies_name_no_version() {
        for body in [
            "<html>login</html>",
            "",
            r#"{"message":"API rate limit exceeded"}"#,
        ] {
            assert!(atom(body).is_empty(), "{body:?}");
        }
    }

    #[test]
    fn test_a9_atom_repeated_prefix_ends() {
        assert!(atom(&ATOM_ID.repeat(MAX_BODY / ATOM_ID.len())).is_empty());
    }

    #[test]
    fn test_a10_newer_is_sorted_unique_and_above_current() {
        let listed = versions(&[
            "0.2.0-beta.4",
            "0.2.0-beta.3",
            "0.1.0",
            "0.2.0-beta.5",
            "0.2.0-beta.5",
        ]);
        let current = &versions(&["0.2.0-beta.3"])[0];
        assert_eq!(
            newer(&listed, current, true),
            versions(&["0.2.0-beta.5", "0.2.0-beta.4"])
        );
    }

    #[test]
    fn test_a11_newer_without_beta_is_stable_only() {
        let listed = versions(&["0.3.0-beta.1", "0.2.0", "0.1.0"]);
        let current = &versions(&["0.1.0"])[0];
        assert_eq!(newer(&listed, current, false), versions(&["0.2.0"]));
    }

    #[test]
    fn test_a12_newer_rejects_build_metadata() {
        let current = &versions(&["0.1.0"])[0];
        assert!(newer(&versions(&["0.2.0+x"]), current, true).is_empty());
    }

    #[test]
    fn test_a13_reaches_the_running_version() {
        let current = &versions(&["0.2.0"])[0];
        let betas = ["0.3.0-beta.2", "0.3.0-beta.1"];
        assert!(!reaches(&versions(&betas), current));
        assert!(reaches(&versions(&[betas[0], betas[1], "0.2.0"]), current));
        assert!(reaches(&versions(&[betas[0], betas[1], "0.1.0"]), current));
        assert!(!reaches(&[], current));
    }

    // ---- One file per processor (plan A1) ----

    /// The asset pair of version `ver` for one processor.
    fn pair(ver: &str, arch: &str, size: u64) -> String {
        format!(
            r#"{{"name":"Zenith-{ver}-{arch}.dmg","size":{size}}},{{"name":"Zenith-{ver}-{arch}.dmg.sha256","size":92}}"#
        )
    }

    fn arm_only(ver: &str) -> String {
        rel(
            &format!("zenith-v{ver}"),
            &format!("[{}]", pair(ver, "aarch64", 48123456)),
        )
    }

    fn both(ver: &str) -> String {
        let arm = pair(ver, "aarch64", 48123456);
        let intel = pair(ver, "x86_64", 50000000);
        rel(&format!("zenith-v{ver}"), &format!("[{arm},{intel}]"))
    }

    fn picked(body: &str, current: &str, arch: Arch) -> Outcome {
        outcome(
            pick(body.as_bytes(), false, arch).expect("feed should parse"),
            &v(current),
        )
    }

    fn offered(version: &str, dmg_size: u64, arch: Arch) -> Outcome {
        Outcome::Available(Release {
            version: v(version),
            dmg_size,
            arch,
        })
    }

    #[test]
    fn test_u1_rosetta_is_an_arm_mac() {
        assert_eq!(native(true, false), Arch::Aarch64);
        assert_eq!(native(false, true), Arch::Aarch64);
        assert_eq!(native(false, false), Arch::X86_64);
    }

    #[test]
    fn test_u2_each_processor_has_its_own_file_name() {
        let name = |arch| {
            Release {
                version: v("0.3.0"),
                dmg_size: 5,
                arch,
            }
            .dmg_name()
        };
        assert_eq!(name(Arch::Aarch64), "Zenith-0.3.0-aarch64.dmg");
        assert_eq!(name(Arch::X86_64), "Zenith-0.3.0-x86_64.dmg");
    }

    #[test]
    fn test_u3_each_processor_gets_its_own_size_and_address() {
        let body = feed(&[both("0.3.0")]);
        for (arch, size, url) in [
            (
                Arch::Aarch64,
                48123456,
                "https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.3.0/Zenith-0.3.0-aarch64.dmg",
            ),
            (
                Arch::X86_64,
                50000000,
                "https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.3.0/Zenith-0.3.0-x86_64.dmg",
            ),
        ] {
            let got = picked(&body, "0.2.0", arch);
            assert_eq!(got, offered("0.3.0", size, arch));
            let Outcome::Available(release) = got else {
                panic!("expected Available");
            };
            assert_eq!(release.dmg_url(), url);
        }
    }

    #[test]
    fn test_u4_intel_never_takes_the_arm_file() {
        let body = feed(&[arm_only("0.3.0")]);
        assert_eq!(picked(&body, "0.2.0", Arch::X86_64), Outcome::UpToDate);
        assert_eq!(
            picked(&body, "0.2.0", Arch::Aarch64),
            offered("0.3.0", 48123456, Arch::Aarch64)
        );
    }

    #[test]
    fn test_u5_an_arm_only_release_is_passed_over_on_intel() {
        let body = feed(&[arm_only("0.4.0"), both("0.3.0")]);
        assert_eq!(
            picked(&body, "0.2.0", Arch::X86_64),
            offered("0.3.0", 50000000, Arch::X86_64)
        );
    }

    #[test]
    fn test_u6_the_intel_file_needs_its_own_checksum() {
        let arm = pair("0.3.0", "aarch64", 48123456);
        let assets = format!(r#"[{arm},{{"name":"Zenith-0.3.0-x86_64.dmg","size":50000000}}]"#);
        let body = feed(&[rel("zenith-v0.3.0", &assets)]);
        assert_eq!(picked(&body, "0.2.0", Arch::X86_64), Outcome::UpToDate);
    }

    #[test]
    fn test_u7_a_cache_without_a_processor_is_for_arm() {
        let old = r#"{"version":"0.1.1","dmg_size":5,"beta":false}"#;
        assert_eq!(parse_cached(old, false, Arch::X86_64), None);
        assert_eq!(
            parse_cached(old, false, Arch::Aarch64),
            Some(Release {
                version: v("0.1.1"),
                dmg_size: 5,
                arch: Arch::Aarch64,
            })
        );
    }

    #[test]
    fn test_a_cache_for_an_unknown_processor_is_not_trusted() {
        let json = r#"{"version":"0.1.1","dmg_size":5,"beta":false,"arch":"arm"}"#;
        assert_eq!(parse_cached(json, false, Arch::Aarch64), None);
        assert_eq!(parse_cached(json, false, Arch::X86_64), None);
    }

    #[test]
    fn test_a_cached_pick_belongs_to_its_processor() {
        let release = Release {
            version: v("0.1.1"),
            dmg_size: 5,
            arch: Arch::X86_64,
        };
        let json = cache_json(&release, false);
        assert_eq!(
            json,
            r#"{"version":"0.1.1","dmg_size":5,"beta":false,"arch":"x86_64"}"#
        );
        assert_eq!(parse_cached(&json, false, Arch::Aarch64), None);
        assert_eq!(parse_cached(&json, false, Arch::X86_64), Some(release));
    }
}
