use super::*;

fn set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

#[test]
fn dev_busy_and_bad_ids_sort_into_other() {
    let ids = sort_ids(
        [
            ("a", false),
            ("d", true),
            ("r", false),
            ("u", false),
            ("Bad.Id", false),
        ],
        [
            ("i", ExtensionOperation::Install),
            ("r", ExtensionOperation::Remove),
            ("u", ExtensionOperation::Upgrade),
        ],
    );
    assert_eq!(ids.installed, set(&["a", "u"]));
    assert_eq!(ids.other, set(&["Bad.Id", "d", "i", "r"]));
}

#[test]
fn store_status_and_events_map() {
    assert_eq!(
        map_status(&ExtensionStatus::NotInstalled),
        HostStatus::NotInstalled
    );
    assert_eq!(map_status(&ExtensionStatus::Installing), HostStatus::Busy);
    assert_eq!(map_status(&ExtensionStatus::Upgrading), HostStatus::Busy);
    assert_eq!(map_status(&ExtensionStatus::Removing), HostStatus::Busy);
    assert_eq!(
        map_status(&ExtensionStatus::Installed(Arc::from("1"))),
        HostStatus::Installed
    );

    assert_eq!(
        map_event(&Event::ExtensionInstalled(Arc::from("a"))),
        Some(ExtEvent::Installed("a".to_string()))
    );
    assert_eq!(
        map_event(&Event::ExtensionUninstalled(Arc::from("a"))),
        Some(ExtEvent::Uninstalled("a".to_string()))
    );
    assert_eq!(
        map_event(&Event::ExtensionsUpdated),
        Some(ExtEvent::Updated)
    );
    assert_eq!(map_event(&Event::StartedReloading), None);
    assert_eq!(
        map_event(&Event::ExtensionFailedToLoad(Arc::from("a"))),
        None
    );
}

#[test]
fn only_a_valid_id_is_installable() {
    assert_eq!(installable("php").as_deref(), Some("php"));
    let long = "a".repeat(65);
    for bad in ["../php", "a/b", "PHP", "", long.as_str(), "a?b", "a b"] {
        assert_eq!(installable(bad), None, "{bad:?}");
    }
}

#[test]
fn only_the_installed_changed_event_means_ready() {
    assert_eq!(
        map_ready(&extension::Event::ExtensionsInstalledChanged),
        Some(ExtEvent::Ready)
    );
    let manifest: extension::ExtensionManifest =
        serde_json::from_str(r#"{"id":"a","name":"a","version":"1","schema_version":1}"#).unwrap();
    assert_eq!(
        map_ready(&extension::Event::ExtensionUninstalled(Arc::new(manifest))),
        None
    );
}
