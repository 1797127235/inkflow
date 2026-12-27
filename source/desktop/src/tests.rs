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
    #[cfg(windows)]
    for file in ["InkFlow-Panel.exe", "InkFlow-Host.exe"] {
        put(&db.root.join(file), "").unwrap();
    }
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
    assert!(read(&db.input_path(), 64000)?.contains("count=7\n"));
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

#[test]
fn import_v14_preserves_shortcut_and_keeps_english_learning_off() -> Result<()> {
    let (_tmp, db) = fixture();
    let mut old = db.profile();
    old["settings"]
        .as_object_mut()
        .unwrap()
        .remove("frequency_mode");
    old["shortcuts"]
        .as_object_mut()
        .unwrap()
        .remove("erase_syllable");
    old["shortcuts"]["edit"] = json!("Shift+BackSpace");
    old["settings"]
        .as_object_mut()
        .unwrap()
        .remove("learn_english");
    old["settings"].as_object_mut().unwrap().remove("reselect");
    old["shortcuts"].as_object_mut().unwrap().remove("reselect");
    db.import_profile(&old)?;
    let p = db.prefs();
    assert_eq!(p["settings"]["learn_english"], false);
    assert_eq!(p["shortcuts"]["erase_syllable"], "");
    #[cfg(not(windows))]
    assert_eq!(p["settings"]["reselect"], false);
    #[cfg(not(windows))]
    assert_eq!(p["shortcuts"]["reselect"], "Control+Shift+BackSpace");
    assert_eq!(p["shortcuts"]["edit"], "Shift+BackSpace");
    Ok(())
}
#[test]
fn frequency_backup_is_not_a_word_import() -> Result<()> {
    let row = json!({"kind":"pinyin","key":"xi'hu","value":"洗护","weight":9000});
    let data = json!([row]);
    let text = dump(&lexicon::weights_file(&data));
    assert_eq!(lexicon::parse_weights(&text)?, data);
    assert!(lexicon::parse_weights(&dump(&data)).is_err());
    assert!(lexicon::parse_weights(&dump(&lexicon::weights_file(&json!([row, row])))).is_err());
    Ok(())
}

#[test]
fn custom_phrases_and_packs_start_empty() -> Result<()> {
    let (_tmp, db) = fixture();
    for scope in ["enabled", "phrases", "packs"] {
        db.grant(scope, true)?;
    }
    let initial = db.describe(false)?;
    assert_eq!(initial["phrases"], json!({}));
    assert_eq!(initial["packs"], json!({}));
    assert!(initial["schema"]["packs"].get("source").is_none());
    let obsolete = json!({"packs":{"旧词库":{"source":"technology","enabled":true}}});
    assert!(db.change(obsolete, true, true).is_err());
    assert!(!db.input_path().exists());

    db.save_vocab(&initial["phrases"], "test 测试\n")?;
    let before = db.prefs()["phrases"].clone();
    assert_eq!(before, json!({"test":"测试"}));
    db.save_vocab(&before, "")?;
    assert_eq!(db.prefs()["phrases"], json!({}));
    assert!(
        read(&db.input_path(), 64000)?
            .lines()
            .any(|l| l == "vocabulary=")
    );
    Ok(())
}

#[test]
fn scene_pack_phrase_transaction() -> Result<()> {
    let (_tmp, db) = fixture();
    let old = db.profile();
    let patch = json!({
        "scenes":{"工作":{"apps":["gedit"],"packs":["开发"],"settings":{"correct":false,"learning":false}}},
        "packs":{"开发":{"enabled":false,"entries":[["cs","测试"]]}},
        "phrases":{"weekly":"{{date}} 周报{{nl}}进度"}
    });
    for scope in ["enabled", "settings", "applications", "scenes", "packs"] {
        db.grant(scope, true)?;
    }
    assert!(db.change(patch.clone(), true, false).is_err());
    assert!(db.describe(false)?.get("phrases").is_none());
    db.grant("phrases", true)?;
    assert_eq!(db.change(patch.clone(), true, true)?["applied"], false);
    assert_eq!(old, db.profile());
    db.change(patch, true, false)?;
    let saved = db.profile();
    assert!(read(&db.home.join("applications.conf"), 4096)?.contains("scene.gedit=工作"));
    assert!(
        db.change(json!({"packs":{"开发":null}}), true, false)
            .is_err()
    );
    assert!(
        db.change(json!({"scenes":{"冲突":{"apps":["gedit"]}}}), true, false)
            .is_err()
    );
    assert!(
        db.change(
            json!({"scenes":{"越权":{"settings":{"learning":true}}}}),
            true,
            false
        )
        .is_err()
    );
    db.undo(true)?;
    assert_eq!(old, db.profile());
    db.import_profile(&saved)?;
    assert_eq!(saved, db.profile());
    db.import_profile(&old)?;
    assert_eq!(old, db.profile());
    Ok(())
}

#[test]
fn phrase_draft_merges_only_local_changes() -> Result<()> {
    let (_tmp, db) = fixture();
    for k in ["enabled", "phrases"] {
        db.grant(k, true)?;
    }
    put(
        &db.home.join("vocabulary.txt"),
        "ab 原词\ncd 保留\nold 删除\n",
    )?;
    let before = db.prefs()["phrases"].clone();
    db.change(json!({"phrases":{"cd":"远端","added":"新词"}}), true, false)?;
    db.save_vocab(&before, "ab 本地\ncd 保留\nef 新增\n")?;
    assert_eq!(
        db.prefs()["phrases"],
        json!({"ab":"本地","cd":"远端","ef":"新增","added":"新词"})
    );
    db.undo(true)?;
    assert_eq!(
        db.prefs()["phrases"],
        json!({"ab":"本地","cd":"保留","ef":"新增"})
    );
    Ok(())
}

#[test]
fn conflicting_phrase_edits_leave_the_whole_draft_unpublished() -> Result<()> {
    let (_tmp, db) = fixture();
    put(&db.home.join("vocabulary.txt"), "ab 原词\n")?;
    let before = db.prefs()["phrases"].clone();
    db.change(
        json!({"phrases":{"ab":"新值","other":"另一条"}}),
        false,
        false,
    )?;
    let saved = db.prefs();
    assert!(db.save_vocab(&before, "ab 冲突\nextra 不应写入\n").is_err());
    assert!(db.save_phrases(&before, &json!({})).is_err());
    assert!(
        db.save_phrases(&before, &json!({"renamed":"原词"}))
            .is_err()
    );
    assert!(
        db.save_phrases(&json!({}), &json!({"other":"冲突"}))
            .is_err()
    );
    assert_eq!(saved, db.prefs());
    db.save_vocab(&before, "ab 新值\n")?;
    assert_eq!(saved, db.prefs());
    db.save_phrases(&json!({"ab":"新值"}), &json!({"renamed":"新值"}))?;
    assert_eq!(
        db.prefs()["phrases"],
        json!({"renamed":"新值","other":"另一条"})
    );
    Ok(())
}

#[test]
fn manual_scene_is_exclusive_and_can_return_to_automatic() -> Result<()> {
    let (_tmp, db) = fixture();
    db.grant("enabled", true)?;
    db.grant("scenes", true)?;
    let file = db.home.join("applications.conf");
    let bindings = || read(&file, 4096);
    let first = json!({"manual":true,"apps":["code"]});
    db.change(json!({"scenes":{"a":first}}), true, false)?;
    let active = bindings()?;
    assert!(active.contains("manual=a\n"));
    let conflict = json!({"scenes":{"b":{"manual":true}}});
    for preview in [true, false] {
        assert!(db.change(conflict.clone(), true, preview).is_err());
        assert_eq!(bindings()?, active);
        assert_eq!(db.prefs()["scenes"], json!({"a":first}));
    }
    let switch = json!({"scenes":{"a":{"apps":["code"]},"b":{"manual":true}}});
    db.change(switch, true, false)?;
    assert!(bindings()?.contains("manual=b\n"));
    assert!(!bindings()?.contains("manual=a\n"));
    db.change(json!({"scenes":{"b":{"manual":false}}}), false, false)?;
    let auto = bindings()?;
    assert!(!auto.contains("manual="));
    assert!(auto.contains("scene.code=a\n"));
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_uses_supported_profile_fields() -> Result<()> {
    let (_tmp, db) = fixture();
    db.initialize()?;
    let mut profile = db.profile();
    assert_eq!(profile["settings"]["personal"], "0");
    assert_eq!(profile["shortcuts"]["switch"], "Control+space");
    profile["shortcuts"]["traditional"] = json!("Control+Shift+f");
    profile["settings"]["surrounding"] = json!("1");
    profile["settings"]["count"] = json!("9");
    db.import_profile(&profile)?;
    assert_eq!(db.prefs()["settings"]["count"], 9);
    assert!(db.prefs()["shortcuts"].get("traditional").is_none());
    assert!(db.prefs()["settings"].get("surrounding").is_none());
    profile["settings"]["unknown"] = json!("1");
    assert!(db.import_profile(&profile).is_err());
    Ok(())
}

#[test]
fn language_and_script_are_independent() -> Result<()> {
    let (_tmp, db) = fixture();
    let mut old = db.profile();
    for key in ["ui_language", "output_script"] {
        old["settings"].as_object_mut().unwrap().remove(key);
    }
    db.import_profile(&old)?;
    assert_eq!(db.prefs()["settings"]["ui_language"], "auto");
    db.change(
        json!({"settings":{"ui_language":"en","output_script":"traditional"}}),
        false,
        false,
    )?;
    assert_eq!(
        db.prefs()["settings"]["english"],
        DEFAULT["settings"]["english"]
    );
    assert!(read(&db.input_path(), 100000)?.contains("output_script=traditional\n"));
    assert!(read(&db.home.join("applications.conf"), 100000)?.contains("ui_language=en\n"));
    for key in ["enabled", "settings"] {
        db.grant(key, true)?;
    }
    assert!(
        db.change(json!({"settings":{"ui_language":"zh-TW"}}), true, false)
            .is_err()
    );
    assert!(
        db.change(json!({"settings":{"output_script":"other"}}), false, false)
            .is_err()
    );
    db.change(json!({"settings":{"ui_language":"zh-TW"}}), false, false)?;
    assert_eq!(db.prefs()["settings"]["output_script"], "traditional");
    Ok(())
}

#[test]
fn sound_mcp_preview_publish_undo_and_legacy_import() -> Result<()> {
    let (_tmp, db) = fixture();
    db.grant("enabled", true)?;
    let patch = json!({"settings":{"sound_enabled":true, "sound_volume":37, "sound_pack":"typewriter", "sound_select":false}});
    assert!(db.change(patch.clone(), true, true).is_err());
    assert!(db.describe(false)?["settings"].get("sound_pack").is_none());
    db.grant("settings", true)?;
    let description = db.describe(false)?;
    assert_eq!(description["settings"]["sound_enabled"]["value"], false);
    assert_eq!(description["settings"]["sound_volume"]["maximum"], 100);
    assert_eq!(
        description["settings"]["sound_pack"]["labels"]["laptop"],
        "薄键 · MacBook"
    );
    assert_eq!(
        description["settings"]["sound_pack"]["labels"]["typewriter"],
        "打字机"
    );
    let laptop = json!({"settings":{"sound_pack":"laptop"}});
    assert_eq!(db.change(laptop.clone(), true, true)?["changes"], laptop);
    let mut old = db.profile();
    old["settings"]
        .as_object_mut()
        .unwrap()
        .retain(|k, _| !k.starts_with("sound_"));
    for invalid in [
        json!({"sound_enabled":1}),
        json!({"sound_volume":-1}),
        json!({"sound_commit_volume":101}),
        json!({"sound_delete_volume":5.5}),
        json!({"sound_pack":"missing"}),
    ] {
        assert!(db.change(json!({"settings":invalid}), true, true).is_err());
    }
    let planned = db.change(patch.clone(), true, true)?;
    assert_eq!(planned["applied"], false);
    assert_eq!(planned["changes"], patch);
    assert!(!db.input_path().exists());
    db.change(patch.clone(), true, false)?;
    let runtime = read(&db.input_path(), 64000)?;
    for line in [
        "sound_enabled=1",
        "sound_volume=37",
        "sound_pack=typewriter",
        "sound_select=0",
    ] {
        assert!(runtime.lines().any(|v| v == line));
    }
    let bindings = db.home.join("applications.conf");
    assert!(
        read(&bindings, 64000)?
            .lines()
            .any(|v| v == "sound_enabled=1")
    );
    assert_eq!(db.describe(true)?["settings"]["sound_volume"], 37);
    db.undo(true)?;
    assert!(
        read(&bindings, 64000)?
            .lines()
            .any(|v| v == "sound_enabled=0")
    );
    assert_eq!(db.prefs()["settings"], DEFAULT["settings"]);
    db.change(patch, true, false)?;
    db.import_profile(&old)?;
    assert_eq!(db.prefs()["settings"], DEFAULT["settings"]);
    Ok(())
}
