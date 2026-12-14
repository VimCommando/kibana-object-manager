use kibana_sync::kibana::spaces::SpacesManifest;
use kibana_sync::test_support::{MockResponse, TestServer};
use serde_json::json;
use std::process::{Command, Output};
use tempfile::TempDir;

fn project(spaces: &[&str]) -> TempDir {
    let dir = TempDir::new().unwrap();
    let mut manifest = SpacesManifest::new();
    for space in spaces {
        manifest.add_space((*space).to_string(), (*space).to_string());
        let objects = dir.path().join(space).join("objects");
        std::fs::create_dir_all(&objects).unwrap();
        std::fs::write(
            objects.join("dashboard.json"),
            json!({
                "type": "dashboard",
                "id": "test-dashboard",
                "attributes": {"title": "Test dashboard"}
            })
            .to_string(),
        )
        .unwrap();
    }
    manifest.write(dir.path().join("spaces.yml")).unwrap();
    dir
}

fn push(dir: &TempDir, mut responses: Vec<MockResponse>) -> Output {
    responses.push(MockResponse {
        method: "GET",
        path: "/api/status",
        status: 200,
        body: json!({"version": {"number": "9.5.5"}}),
    });
    let server = TestServer::new(responses);
    Command::new(env!("CARGO_BIN_EXE_kibob"))
        .env_clear()
        .env("KIBANA_URL", server.url().as_str())
        .env("KIBANA_REQUEST_TIMEOUT", "5")
        .env("KIBANA_CONNECT_TIMEOUT", "5")
        .current_dir(dir.path())
        .args(["--env", "missing.env", "push", "--api", "saved_objects"])
        .output()
        .unwrap()
}

#[test]
fn saved_object_import_failures_exit_one_without_success_summary() {
    for (status, body) in [
        (500, json!({"message": "Import failed"})),
        (200, json!({"success": false, "errors": []})),
        (
            200,
            json!({"success": true, "errors": [{"message": "Invalid object"}]}),
        ),
    ] {
        let dir = project(&["default"]);
        let output = push(
            &dir,
            vec![MockResponse {
                method: "POST",
                path: "/api/saved_objects/_import?overwrite=true",
                status,
                body,
            }],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(output.stdout.is_empty());
        assert!(stderr.contains("Push failed:"), "{stderr}");
        assert!(stderr.contains("default"), "{stderr}");
        assert!(!stderr.contains("Push complete:"), "{stderr}");
        assert!(!stderr.contains("Successfully pushed"), "{stderr}");
    }
}

#[test]
fn failed_space_does_not_cancel_other_started_space_pushes() {
    let dir = project(&["default", "esdiag"]);
    std::fs::write(dir.path().join("default/objects/dashboard.json"), "{").unwrap();
    let output = push(
        &dir,
        vec![MockResponse {
            method: "POST",
            path: "/s/esdiag/api/saved_objects/_import?overwrite=true",
            status: 200,
            body: json!({"success": true, "errors": []}),
        }],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("Failed to parse JSON"), "{stderr}");
    assert!(
        stderr.contains("Pushed 1 saved object(s) for space esdiag"),
        "{stderr}"
    );
    assert!(!stderr.contains("Successfully pushed"), "{stderr}");
}

#[test]
fn successful_saved_object_push_still_exits_zero() {
    let dir = project(&["default"]);
    let output = push(
        &dir,
        vec![MockResponse {
            method: "POST",
            path: "/api/saved_objects/_import?overwrite=true",
            status: 200,
            body: json!({"success": true, "errors": []}),
        }],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(output.stdout.is_empty());
    assert!(
        stderr.contains("Successfully pushed 1 object(s)"),
        "{stderr}"
    );
}
