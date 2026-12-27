//! Regression coverage for the on-disk v0.13 format and the shared MCP/UI path.
use super::*;
fn fixture() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("inkflow");
    let db = Store {
        root: base.clone(),
        base,
        home: dir.path().join("inkflow-studio"),
    };
    put(&db.base.join(".managed"), IDENT).unwrap();
    (dir, db)
}
#[test]
fn legacy_roundtrip_and_permissions() -> Result<()> {
    let (_tmp, db) = fixture();
    db.save(
        "settings.json",
        &json!({"count":"6","mixed":"0","scheme":"xiaohe"}),
    )?;
    db.save("keymap.json", &json!({"switch":"Shift_L"}))?;
    let profile = db.profile();
    assert_eq!(profile["settings"]["count"], "6");
    assert_eq!(profile["settings"]["mixed"], "0");
    assert_eq!(db.prefs()["shortcuts"]["switch"], "Shift_L");
    assert!(db.describe(false).is_err());
    for k in ["enabled", "settings"] {
        db.grant(k, true)?;
    }
    let description = db.describe(false)?;
    for (k, opt) in REG["settings"].as_object().unwrap() {
        assert_eq!(
            description["settings"].get(k).is_some(),
            opt["scope"] == "settings"
        );
    }
    for patch in [
        json!({"settings":{"count":"7"}}),
        json!({"settings":{"mixed":1}}),
        json!({"settings":{"surrounding":true}}),
        json!({"enabled":true}),
    ] {
        assert!(db.change(patch, true, false).is_err());
    }
    db.change(json!({"settings":{"mixed":true}}), false, false)?;
    db.import_profile(&profile)?;
    assert_eq!(profile, db.profile());
    Ok(())
}
#[test]
fn user_edits_take_precedence() -> Result<()> {
    let (_tmp, db) = fixture();
    for k in ["enabled", "settings", "applications", "shortcuts"] {
        db.grant(k, true)?;
    }
    let patch = json!({"settings":{"count":7},"applications":{"code":"en"},"shortcuts":{"switch":"Shift_R"}});
    let old = db.profile();
    assert!(
        !db.change(patch.clone(), true, true)?["applied"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(db.profile(), old);
    assert!(
        db.change(json!({"shortcuts":{"switch":"F6"}}), true, false)
            .is_err()
    );
    db.change(patch.clone(), true, false)?;
    assert!(read(&db.base.join("input.conf"), 64000)?.contains("count=7\n"));
    db.undo(true)?;
    assert_eq!(db.profile(), old);
    db.change(patch, true, false)?;
    db.grant("settings", false)?;
    assert!(db.undo(true).is_err());
    db.grant("settings", true)?;
    db.change(json!({"settings":{"count":8}}), false, false)?;
    assert!(db.undo(true).is_err());
    assert_eq!(db.prefs()["settings"]["count"], 8);
    Ok(())
}
#[test]
fn theme_round_trip() -> Result<()> {
    let data = json!({"manifest":{"name":"细线"},"tsx":"import './palette';","modules":{"palette.ts":"export const background = 0;"}});
    assert_eq!(themes::bundle(themes::unpack(&data)?), data);
    assert!(
        themes::unpack(&json!({"manifest":{"name":"x"},"tsx":"x","modules":{"../test.ts":"x"}}))
            .is_err()
    );
    Ok(())
}
