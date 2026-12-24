//! The GitHub token and the derived sync key in the macOS Keychain (plan UI-56, 56.4 step D).
//!
//! Never `zed_credentials_provider::global`: on the Dev channel it stores plaintext JSON. Every
//! Keychain call has a 120 s timeout and is never retried: a prompt nobody answers must not hold
//! sync forever. Errors carry no OS text and no entry contents. No logging here.

use std::{sync::Arc, time::Duration};

use gpui::{App, AppContext as _, BackgroundExecutor, FutureExt as _, Task};
use zeroize::Zeroizing;

use crate::{
    KEY_LEN,
    envelope::is_valid_sync_id,
    github::{GithubClient, GithubError, GithubToken, TokenFingerprint, valid_login},
};

/// Generous because the system may ask the user to unlock.
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(120);
/// The Keychain entry of the GitHub token; its account is the GitHub login.
pub const GITHUB_ENTRY: &str = "zenith-settings-sync:github";

/// An OAuth app cannot revoke a token without its client secret, so sign-out says where to do it.
pub const SIGNED_OUT_TEXT: &str = "Signed out. Zenith removed the GitHub token and the sync key from this Mac's Keychain. To revoke the token on GitHub too, remove Zenith at github.com/settings/applications.";

/// Every message is static: no OS error text, no entry contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeychainError {
    #[error("the Keychain did not answer in time")]
    Timeout,
    #[error("the Keychain could not complete the request")]
    Failed,
    #[error("the Keychain entry is not in the expected form")]
    BadEntry,
    #[error("the sync id is not valid")]
    BadSyncId,
    #[error("the GitHub login is not valid")]
    BadLogin,
}

/// The platform credential store, behind a trait so tests can make it fail or hang.
pub trait Keychain: Send + Sync + 'static {
    fn read(&self, key: &str, cx: &App) -> Task<gpui::Result<Option<(String, Vec<u8>)>>>;
    fn write(&self, key: &str, account: &str, secret: &[u8], cx: &App) -> Task<gpui::Result<()>>;
    /// Adds the entry only if none exists for `key` under the same `account` (atomic on the real
    /// Keychain, where server and account together are the clash key, `gpui_apple/src/keychain.rs`
    /// `write_credentials_if_not_exists`): `Ok(false)` means one exists and was left as it was. An
    /// entry under another account is no clash: the new one is added next to it. A call that timed
    /// out may still land later.
    fn write_new(
        &self,
        key: &str,
        account: &str,
        secret: &[u8],
        cx: &App,
    ) -> Task<gpui::Result<bool>>;
    /// A missing entry is an error here, as on the real Keychain; use [`delete_entry`].
    fn delete(&self, key: &str, cx: &App) -> Task<gpui::Result<()>>;
}

pub struct SystemKeychain;

impl Keychain for SystemKeychain {
    fn read(&self, key: &str, cx: &App) -> Task<gpui::Result<Option<(String, Vec<u8>)>>> {
        cx.read_credentials(key)
    }

    fn write(&self, key: &str, account: &str, secret: &[u8], cx: &App) -> Task<gpui::Result<()>> {
        cx.write_credentials(key, account, secret)
    }

    #[cfg(target_os = "macos")]
    fn write_new(
        &self,
        key: &str,
        account: &str,
        secret: &[u8],
        cx: &App,
    ) -> Task<gpui::Result<bool>> {
        cx.write_credentials_if_not_exists(key, account, secret)
    }

    /// Only macOS has the atomic add; Zenith's Keychain is macOS-only.
    #[cfg(not(target_os = "macos"))]
    fn write_new(&self, _: &str, _: &str, _: &[u8], _: &App) -> Task<gpui::Result<bool>> {
        Task::ready(Err(std::io::Error::other("unsupported platform").into()))
    }

    fn delete(&self, key: &str, cx: &App) -> Task<gpui::Result<()>> {
        cx.delete_credentials(key)
    }
}

/// `zenith-settings-sync:key:<sync_id>`; the id goes into an OS entry name, so it is held to the
/// UUID alphabet first.
pub fn key_entry(sync_id: &str) -> Result<String, KeychainError> {
    if is_valid_sync_id(sync_id) {
        Ok(format!("zenith-settings-sync:key:{sync_id}"))
    } else {
        Err(KeychainError::BadSyncId)
    }
}

async fn timed<T: 'static>(
    task: Task<gpui::Result<T>>,
    executor: &BackgroundExecutor,
) -> Result<T, KeychainError> {
    task.with_timeout(KEYCHAIN_TIMEOUT, executor)
        .await
        .map_err(|_| KeychainError::Timeout)?
        .map_err(|_| KeychainError::Failed)
}

/// The stored secret zeroes itself on drop.
type Stored = Option<(String, Zeroizing<Vec<u8>>)>;

fn read_entry(
    keychain: &dyn Keychain,
    entry: &str,
    cx: &App,
) -> Task<Result<Stored, KeychainError>> {
    let read = keychain.read(entry, cx);
    let executor = cx.background_executor().clone();
    cx.background_spawn(async move {
        let stored = timed(read, &executor).await?;
        Ok(stored.map(|(account, bytes)| (account, Zeroizing::new(bytes))))
    })
}

#[cfg(test)]
fn write_entry(
    keychain: &dyn Keychain,
    entry: &str,
    account: &str,
    secret: &[u8],
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    let write = keychain.write(entry, account, secret, cx);
    let executor = cx.background_executor().clone();
    cx.background_spawn(async move { timed(write, &executor).await })
}

/// Deletes the entry when `matches` accepts the stored bytes: `Ok(true)` when it deleted,
/// `Ok(false)` when nothing was stored or the stored value did not match. The real Keychain
/// reports a missing item as an error, so look first. There is no compare-and-delete, so read,
/// compare and delete are not atomic. Only a load, a sign-out and a rejection share the session's
/// one task slot and never overlap; `save_github_token` does not, so a sign-in must save through
/// that slot (56.5f), or a delete that already matched could remove the token it just stored.
fn delete_entry_if(
    keychain: &Arc<dyn Keychain>,
    entry: String,
    matches: impl FnOnce(&[u8]) -> bool + 'static,
    cx: &App,
) -> Task<Result<bool, KeychainError>> {
    let read = read_entry(keychain.as_ref(), &entry, cx);
    let keychain = keychain.clone();
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let Some((_, stored)) = read.await? else {
            return Ok(false);
        };
        if !matches(&stored) {
            return Ok(false);
        }
        let delete = cx.update(|cx| keychain.delete(&entry, cx));
        timed(delete, &executor).await.map(|()| true)
    })
}

/// Deleting nothing is a success.
fn delete_entry(
    keychain: &Arc<dyn Keychain>,
    entry: String,
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    let deleted = delete_entry_if(keychain, entry, |_| true, cx);
    cx.spawn(async move |_| deleted.await.map(drop))
}

/// Stores the client's token under its login. Both were validated by `GithubClient::connect`;
/// the login is checked again here so nothing odd can reach the Keychain. Tests only: a sign-in
/// uses [`replace_github_token`].
#[cfg(test)]
pub fn save_github_token(
    keychain: &dyn Keychain,
    client: &GithubClient,
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    if !valid_login(client.login()) {
        return Task::ready(Err(KeychainError::BadLogin));
    }
    write_entry(
        keychain,
        GITHUB_ENTRY,
        client.login(),
        client.token.secret_bytes(),
        cx,
    )
}

/// What a sign-in stores (56.5f, O4): the old entry is deleted first, then the new one added only
/// if none exists under this login, so an entry some other program created (with its own access
/// list) is never reused, not even one that appears between the two steps under the same login
/// (that is `Failed`). Residual: one that appears under another account is no clash for the
/// Keychain, so the token is added next to it and a later read may return either. A write that
/// timed out may still land later. Only a sign-in calls this, through the session's task slot.
pub fn replace_github_token(
    keychain: &Arc<dyn Keychain>,
    client: &GithubClient,
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    if !valid_login(client.login()) {
        return Task::ready(Err(KeychainError::BadLogin));
    }
    let deleted = delete_entry(keychain, GITHUB_ENTRY.to_string(), cx);
    let keychain = keychain.clone();
    let login = client.login().to_owned();
    let secret = Zeroizing::new(client.token.secret_bytes().to_vec());
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        deleted.await?;
        let write = cx.update(|cx| keychain.write_new(GITHUB_ENTRY, &login, &secret, cx));
        match timed(write, &executor).await? {
            true => Ok(()),
            false => Err(KeychainError::Failed),
        }
    })
}

/// The stored login and token; `None` when nothing is stored. A stored value that is not a token
/// (or an account that is not a login) is `BadEntry`.
pub fn load_github_token(
    keychain: &dyn Keychain,
    cx: &App,
) -> Task<Result<Option<(String, GithubToken)>, KeychainError>> {
    let read = read_entry(keychain, GITHUB_ENTRY, cx);
    cx.background_spawn(async move {
        let Some((login, bytes)) = read.await? else {
            return Ok(None);
        };
        let text = std::str::from_utf8(&bytes).map_err(|_| KeychainError::BadEntry)?;
        let token = GithubToken::parse(text).map_err(|_: GithubError| KeychainError::BadEntry)?;
        if !valid_login(&login) {
            return Err(KeychainError::BadEntry);
        }
        Ok(Some((login, token)))
    })
}

pub fn delete_github_token(
    keychain: &Arc<dyn Keychain>,
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    delete_entry(keychain, GITHUB_ENTRY.to_string(), cx)
}

/// Deletes the token entry only when it still holds the token `fingerprint` names (`Ok(false)`:
/// it holds another token, or none). A late "rejected" must not remove a newer sign-in.
pub fn delete_github_token_if(
    keychain: &Arc<dyn Keychain>,
    fingerprint: TokenFingerprint,
    cx: &App,
) -> Task<Result<bool, KeychainError>> {
    delete_entry_if(
        keychain,
        GITHUB_ENTRY.to_string(),
        move |stored| TokenFingerprint::of(stored) == fingerprint,
        cx,
    )
}

/// The derived key is stored under the sync id's entry, with the sync id as the account. Tests
/// only: a setup step uses [`replace_sync_key`].
#[cfg(test)]
pub fn save_sync_key(
    keychain: &dyn Keychain,
    sync_id: &str,
    key: &[u8; KEY_LEN],
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    match key_entry(sync_id) {
        Ok(entry) => write_entry(keychain, &entry, sync_id, key, cx),
        Err(error) => Task::ready(Err(error)),
    }
}

/// What a setup step stores (56.5f, O4): the same delete, then add-only write as
/// [`replace_github_token`], so a key entry some other program created is never reused. The
/// account is the sync id, as [`load_sync_key`] requires. Only a setup step calls this, through
/// the session's task slot.
pub fn replace_sync_key(
    keychain: &Arc<dyn Keychain>,
    sync_id: &str,
    key: &[u8; KEY_LEN],
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    let entry = match key_entry(sync_id) {
        Ok(entry) => entry,
        Err(error) => return Task::ready(Err(error)),
    };
    let deleted = delete_entry(keychain, entry.clone(), cx);
    let keychain = keychain.clone();
    let account = sync_id.to_owned();
    let secret = Zeroizing::new(*key);
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        deleted.await?;
        let write = cx.update(|cx| keychain.write_new(&entry, &account, secret.as_slice(), cx));
        match timed(write, &executor).await? {
            true => Ok(()),
            false => Err(KeychainError::Failed),
        }
    })
}

/// `None` when nothing is stored; a value of the wrong length or under another account is
/// `BadEntry`.
pub fn load_sync_key(
    keychain: &dyn Keychain,
    sync_id: &str,
    cx: &App,
) -> Task<Result<Option<Zeroizing<[u8; KEY_LEN]>>, KeychainError>> {
    let entry = match key_entry(sync_id) {
        Ok(entry) => entry,
        Err(error) => return Task::ready(Err(error)),
    };
    let read = read_entry(keychain, &entry, cx);
    let sync_id = sync_id.to_owned();
    cx.background_spawn(async move {
        let Some((account, bytes)) = read.await? else {
            return Ok(None);
        };
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        if account != sync_id || bytes.len() != KEY_LEN {
            return Err(KeychainError::BadEntry);
        }
        key.copy_from_slice(&bytes);
        Ok(Some(key))
    })
}

pub fn delete_sync_key(
    keychain: &Arc<dyn Keychain>,
    sync_id: &str,
    cx: &App,
) -> Task<Result<(), KeychainError>> {
    match key_entry(sync_id) {
        Ok(entry) => delete_entry(keychain, entry, cx),
        Err(error) => Task::ready(Err(error)),
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Mutex};

    use gpui::TestAppContext;
    use http_client::{AsyncBody, FakeHttpClient, Response};

    use super::*;
    use crate::github::Transport;

    const SYNC_ID: &str = "0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0";

    /// A signed-in client as `connect` would build it, without the network.
    fn client(cx: &TestAppContext, login: &str, token: &str) -> GithubClient {
        let http = FakeHttpClient::create(|_| async {
            Ok(Response::builder()
                .status(500)
                .body(AsyncBody::empty())
                .unwrap())
        });
        GithubClient {
            transport: Arc::new(Transport::new(http, cx.executor())),
            token: GithubToken::parse(token).expect("token"),
            login: login.to_owned(),
            user_id: 1,
        }
    }

    #[derive(Default)]
    struct FakeKeychain {
        entries: Mutex<HashMap<String, (String, Vec<u8>)>>,
        /// Which calls never answer: "read", "write" or "delete".
        hang: Mutex<Vec<&'static str>>,
        /// Writes fail with an OS-looking text that must never surface.
        fail_write: Mutex<bool>,
    }

    impl FakeKeychain {
        fn hangs(&self, call: &str) -> bool {
            self.hang.lock().expect("lock").contains(&call)
        }

        fn put(&self, key: &str, account: &str, secret: &[u8]) {
            self.entries
                .lock()
                .expect("lock")
                .insert(key.into(), (account.into(), secret.to_vec()));
        }

        fn get(&self, key: &str) -> Option<(String, Vec<u8>)> {
            self.entries.lock().expect("lock").get(key).cloned()
        }
    }

    impl Keychain for FakeKeychain {
        fn read(&self, key: &str, cx: &App) -> Task<gpui::Result<Option<(String, Vec<u8>)>>> {
            if self.hangs("read") {
                return cx.background_spawn(futures::future::pending());
            }
            Task::ready(Ok(self.get(key)))
        }

        fn write(
            &self,
            key: &str,
            account: &str,
            secret: &[u8],
            cx: &App,
        ) -> Task<gpui::Result<()>> {
            if self.hangs("write") {
                return cx.background_spawn(futures::future::pending());
            }
            if *self.fail_write.lock().expect("lock") {
                return Task::ready(Err(
                    std::io::Error::other("OSStatus -25308 for gho_SECRET").into()
                ));
            }
            self.put(key, account, secret);
            Task::ready(Ok(()))
        }

        fn write_new(
            &self,
            key: &str,
            account: &str,
            secret: &[u8],
            cx: &App,
        ) -> Task<gpui::Result<bool>> {
            if self.get(key).is_some_and(|(stored, _)| stored == account) {
                return Task::ready(Ok(false));
            }
            let written = self.write(key, account, secret, cx);
            cx.background_spawn(async move { written.await.map(|()| true) })
        }

        fn delete(&self, key: &str, cx: &App) -> Task<gpui::Result<()>> {
            if self.hangs("delete") {
                return cx.background_spawn(futures::future::pending());
            }
            let removed = self.entries.lock().expect("lock").remove(key);
            Task::ready(
                removed
                    .map(drop)
                    .ok_or_else(|| std::io::Error::other("item not found").into()),
            )
        }
    }

    /// Runs the fake clock past the timeout once the work has parked on the hung Keychain.
    async fn expire<T: 'static>(
        cx: &mut TestAppContext,
        task: Task<Result<T, KeychainError>>,
    ) -> Result<T, KeychainError> {
        cx.run_until_parked();
        cx.executor()
            .advance_clock(KEYCHAIN_TIMEOUT + Duration::from_secs(1));
        task.await
    }

    #[gpui::test]
    async fn d1_token_round_trip(cx: &mut TestAppContext) {
        let fake = Arc::new(FakeKeychain::default());
        let keychain: Arc<dyn Keychain> = fake.clone();
        let octo = client(cx, "octo-cat1", "gho_SECRET");
        cx.update(|cx| save_github_token(fake.as_ref(), &octo, cx))
            .await
            .expect("save");
        assert_eq!(
            fake.get(GITHUB_ENTRY),
            Some(("octo-cat1".into(), b"gho_SECRET".to_vec()))
        );
        let (login, token) = cx
            .update(|cx| load_github_token(fake.as_ref(), cx))
            .await
            .expect("load")
            .expect("stored");
        assert_eq!(login, "octo-cat1");
        assert_eq!(format!("{token:?}"), "***");
        cx.update(|cx| delete_github_token(&keychain, cx))
            .await
            .expect("delete");
        assert_eq!(fake.get(GITHUB_ENTRY), None);
    }

    #[gpui::test]
    async fn d2_key_round_trip(cx: &mut TestAppContext) {
        let fake = Arc::new(FakeKeychain::default());
        let keychain: Arc<dyn Keychain> = fake.clone();
        let key = [7u8; KEY_LEN];
        cx.update(|cx| save_sync_key(fake.as_ref(), SYNC_ID, &key, cx))
            .await
            .expect("save");
        assert_eq!(
            fake.get(&format!("zenith-settings-sync:key:{SYNC_ID}")),
            Some((SYNC_ID.into(), key.to_vec()))
        );
        let loaded = cx
            .update(|cx| load_sync_key(fake.as_ref(), SYNC_ID, cx))
            .await
            .expect("load")
            .expect("stored");
        assert_eq!(*loaded, key);
        cx.update(|cx| delete_sync_key(&keychain, SYNC_ID, cx))
            .await
            .expect("delete");
        assert_eq!(
            cx.update(|cx| load_sync_key(fake.as_ref(), SYNC_ID, cx))
                .await,
            Ok(None)
        );
    }

    #[gpui::test]
    async fn d3_wrong_length_or_account_key_is_a_bad_entry(cx: &mut TestAppContext) {
        let fake = FakeKeychain::default();
        let entry = key_entry(SYNC_ID).expect("entry");
        for (account, bytes) in [
            (SYNC_ID, vec![1u8; KEY_LEN - 1]),
            (SYNC_ID, vec![1u8; KEY_LEN + 1]),
            (SYNC_ID, Vec::new()),
            ("someone-else", vec![1u8; KEY_LEN]),
        ] {
            fake.put(&entry, account, &bytes);
            let result = cx.update(|cx| load_sync_key(&fake, SYNC_ID, cx)).await;
            assert_eq!(
                result.err(),
                Some(KeychainError::BadEntry),
                "{account} {}",
                bytes.len()
            );
        }
    }

    #[gpui::test]
    async fn d4_a_stored_value_that_is_not_a_token_is_a_bad_entry(cx: &mut TestAppContext) {
        let fake = FakeKeychain::default();
        let bad: [(&str, &[u8]); 4] = [
            ("octo", b"gho bad"),
            ("octo", b"gho_SECRET\n"),
            ("octo", &[0xff, 0xfe]),
            ("not a login", b"gho_SECRET"),
        ];
        for (account, bytes) in bad {
            fake.put(GITHUB_ENTRY, account, bytes);
            let result = cx.update(|cx| load_github_token(&fake, cx)).await;
            assert_eq!(result.err(), Some(KeychainError::BadEntry), "{account}");
        }
    }

    #[gpui::test]
    async fn d5_missing_entries_load_as_none_and_delete_as_ok(cx: &mut TestAppContext) {
        let fake = Arc::new(FakeKeychain::default());
        let keychain: Arc<dyn Keychain> = fake.clone();
        assert_eq!(
            cx.update(|cx| load_github_token(fake.as_ref(), cx))
                .await
                .map(|v| v.is_none()),
            Ok(true)
        );
        assert_eq!(
            cx.update(|cx| load_sync_key(fake.as_ref(), SYNC_ID, cx))
                .await,
            Ok(None)
        );
        cx.update(|cx| delete_github_token(&keychain, cx))
            .await
            .expect("no token");
        cx.update(|cx| delete_sync_key(&keychain, SYNC_ID, cx))
            .await
            .expect("no key");
    }

    #[gpui::test]
    async fn d6_a_keychain_that_never_answers_times_out(cx: &mut TestAppContext) {
        let fake = Arc::new(FakeKeychain::default());
        let keychain: Arc<dyn Keychain> = fake.clone();
        let hang = |call| fake.hang.lock().expect("lock").push(call);

        hang("read");
        let task = cx.update(|cx| load_github_token(fake.as_ref(), cx));
        assert_eq!(expire(cx, task).await.err(), Some(KeychainError::Timeout));
        let task = cx.update(|cx| delete_github_token(&keychain, cx));
        assert_eq!(expire(cx, task).await.err(), Some(KeychainError::Timeout));
        fake.hang.lock().expect("lock").clear();

        hang("write");
        let octo = client(cx, "octo", "gho_SECRET");
        let task = cx.update(|cx| save_github_token(fake.as_ref(), &octo, cx));
        assert_eq!(expire(cx, task).await.err(), Some(KeychainError::Timeout));
        fake.hang.lock().expect("lock").clear();

        fake.put(GITHUB_ENTRY, "octo", b"gho_SECRET");
        hang("delete");
        let task = cx.update(|cx| delete_github_token(&keychain, cx));
        assert_eq!(expire(cx, task).await.err(), Some(KeychainError::Timeout));
    }

    #[gpui::test]
    async fn d7_entry_names_and_bad_ids_and_logins(cx: &mut TestAppContext) {
        assert_eq!(GITHUB_ENTRY, "zenith-settings-sync:github");
        assert_eq!(
            key_entry(SYNC_ID).as_deref(),
            Ok("zenith-settings-sync:key:0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0")
        );
        assert!(SIGNED_OUT_TEXT.contains("github.com/settings/applications"));

        let fake = Arc::new(FakeKeychain::default());
        let keychain: Arc<dyn Keychain> = fake.clone();
        for bad in [
            "",
            "abc",
            "../../etc",
            &"a".repeat(37),
            "zzzzzzzz-4f50-4162-8394-a5b6c7d8e9f0",
        ] {
            assert_eq!(key_entry(bad), Err(KeychainError::BadSyncId), "{bad}");
            let saved = cx
                .update(|cx| save_sync_key(fake.as_ref(), bad, &[0; KEY_LEN], cx))
                .await;
            assert_eq!(saved, Err(KeychainError::BadSyncId));
            let loaded = cx.update(|cx| load_sync_key(fake.as_ref(), bad, cx)).await;
            assert_eq!(loaded.err(), Some(KeychainError::BadSyncId));
            let deleted = cx.update(|cx| delete_sync_key(&keychain, bad, cx)).await;
            assert_eq!(deleted, Err(KeychainError::BadSyncId));
        }
        for login in [
            "",
            "a b",
            "a/b",
            &"a".repeat(65),
            &"a".repeat(40),
            "octo_cat",
        ] {
            let bad = client(cx, login, "gho_SECRET");
            let saved = cx
                .update(|cx| save_github_token(fake.as_ref(), &bad, cx))
                .await;
            assert_eq!(saved, Err(KeychainError::BadLogin), "{login:?}");
        }
        // A token that is not one cannot be built, so it can never be saved.
        for token in ["", "gho SECRET"] {
            assert!(GithubToken::parse(token).is_err(), "{token:?}");
        }
        assert!(fake.entries.lock().expect("lock").is_empty());
    }

    #[gpui::test]
    async fn delete_if_matches_only(cx: &mut TestAppContext) {
        let fake = Arc::new(FakeKeychain::default());
        let keychain: Arc<dyn Keychain> = fake.clone();
        let fingerprint = GithubToken::parse("gho_SECRET")
            .expect("token")
            .fingerprint();
        assert_eq!(format!("{fingerprint:?}"), "***");

        fake.put(GITHUB_ENTRY, "octo", b"gho_SECRET");
        let same = cx
            .update(|cx| delete_github_token_if(&keychain, fingerprint, cx))
            .await;
        assert_eq!(same, Ok(true));
        assert_eq!(fake.get(GITHUB_ENTRY), None);

        for stored in [&b"gho_NEWER"[..], &[0xff][..]] {
            fake.put(GITHUB_ENTRY, "octo", stored);
            let other = cx
                .update(|cx| delete_github_token_if(&keychain, fingerprint, cx))
                .await;
            assert_eq!(other, Ok(false), "{stored:?}");
            assert_eq!(
                fake.get(GITHUB_ENTRY),
                Some(("octo".into(), stored.to_vec()))
            );
        }

        fake.entries.lock().expect("lock").clear();
        let nothing = cx
            .update(|cx| delete_github_token_if(&keychain, fingerprint, cx))
            .await;
        assert_eq!(nothing, Ok(false));

        fake.put(GITHUB_ENTRY, "octo", b"gho_SECRET");
        fake.hang.lock().expect("lock").push("read");
        let task = cx.update(|cx| delete_github_token_if(&keychain, fingerprint, cx));
        assert_eq!(expire(cx, task).await, Err(KeychainError::Timeout));
        assert!(fake.get(GITHUB_ENTRY).is_some());
    }

    #[gpui::test]
    async fn d8_error_text_is_static(cx: &mut TestAppContext) {
        let fake = FakeKeychain::default();
        *fake.fail_write.lock().expect("lock") = true;
        let octo = client(cx, "octo", "gho_SECRET");
        let error = cx
            .update(|cx| save_github_token(&fake, &octo, cx))
            .await
            .expect_err("the write fails");
        assert_eq!(error, KeychainError::Failed);
        assert_eq!(
            error.to_string(),
            "the Keychain could not complete the request"
        );
        assert_eq!(format!("{error:?}"), "Failed");
        let all = [
            (
                KeychainError::Timeout,
                "the Keychain did not answer in time",
            ),
            (
                KeychainError::BadEntry,
                "the Keychain entry is not in the expected form",
            ),
            (KeychainError::BadSyncId, "the sync id is not valid"),
            (KeychainError::BadLogin, "the GitHub login is not valid"),
        ];
        for (error, text) in all {
            assert_eq!(error.to_string(), text);
        }
    }
}
