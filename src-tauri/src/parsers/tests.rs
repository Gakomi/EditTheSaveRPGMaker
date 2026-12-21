use super::*;
use serde_json::json;
use std::path::PathBuf;

const ACE: &[u8] = include_bytes!("../../tests/fixtures/save.rvdata2");

#[test]
fn inspect_classic_fields_and_reconcile_mapped_edits() {
    let path = Path::new("unknown.dat");
    let mut ace = SaveDocument::detect(path, ACE).unwrap();
    assert_eq!(ace.engine, Engine::VXAce);
    ace.metadata.steps = 123;
    let mut view = ace.reconcile(false).unwrap();
    let contents = &mut view.raw["fields"]["Stream 2"];
    assert_eq!(contents[":party"]["@steps"], 123);
    assert_eq!(contents[":plugin"][0]["$class"], "Table");
    contents[":party"]["@gold"] = json!(777);
    contents[":plugin"][0]["bytes"][20] = json!(18);
    let edited = view.reconcile(true).unwrap();
    assert_eq!(edited.metadata.gold, 777);
    assert_eq!(
        edited.reconcile(false).unwrap().raw["fields"]["Stream 2"][":plugin"][0]["bytes"][20],
        18
    );

    let mut lcf = SaveDocument::detect(path, &lsd(false))
        .unwrap()
        .reconcile(false)
        .unwrap();
    lcf.raw["fields"]["109 Inventory"]["21"] = json!([85]);
    lcf.raw["fields"]["Other chunks"]["110"][1] = json!(8);
    let updated = lcf.reconcile(true).unwrap();
    assert_eq!(updated.metadata.gold, 85);
    assert_eq!(
        updated.reconcile(false).unwrap().raw["fields"]["Other chunks"]["110"][1],
        8
    );
}

#[test]
fn ace_matches_ruby_dump_after_edits_including_links_and_custom_classes() {
    let mut doc = SaveDocument::decode(Engine::VXAce, ACE).unwrap();
    assert_eq!(doc.encode().unwrap(), ACE);
    assert_eq!(doc.actors[0].exp, 700);
    assert_eq!(doc.actors[0].luck, 8);
    assert_eq!(doc.inventory.weapons[&4], 3);
    assert_eq!(doc.inventory.armors[&9], 1);
    assert_eq!(doc.variables[&2], Variable::String("map".into()));
    doc.metadata.gold = 100000;
    doc.variables.insert(1, Variable::Number((-99999).into()));
    let restored: SaveDocument =
        serde_json::from_slice(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let bytes = restored.encode().unwrap();
    assert_eq!(bytes, include_bytes!("../../tests/fixtures/edited.rvdata2"));
}

#[test]
fn rgss_layouts_and_game_databases() {
    for (engine, ext, bytes) in [
        (Engine::VXAce, "rvdata2", ACE),
        (
            Engine::VX,
            "rvdata",
            include_bytes!("../../tests/fixtures/save.rvdata").as_slice(),
        ),
        (
            Engine::XP,
            "rxdata",
            include_bytes!("../../tests/fixtures/save.rxdata").as_slice(),
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("Data");
        fs::create_dir(&data).unwrap();
        let saves = if engine == Engine::VX {
            root.path().to_owned()
        } else {
            root.path().join("Save")
        };
        fs::create_dir_all(&saves).unwrap();
        let path = saves.join(format!("Save01.{ext}"));
        fs::write(&path, bytes).unwrap();
        fs::write(
            data.join(format!("Actors.{ext}")),
            include_bytes!("../../tests/fixtures/Actors.rvdata2"),
        )
        .unwrap();
        fs::write(
            data.join(format!("Items.{ext}")),
            include_bytes!("../../tests/fixtures/Items.rvdata2"),
        )
        .unwrap();
        fs::write(
            data.join(format!("System.{ext}")),
            include_bytes!("../../tests/fixtures/System.rvdata2"),
        )
        .unwrap();
        let mut doc = SaveDocument::open(path).unwrap();
        assert_eq!(doc.engine, engine);
        assert_eq!(doc.names.items[&5], "Potion");
        assert_eq!(doc.names.item_descriptions[&5], "体力を回復する");
        assert_eq!(doc.names.actors[&1], "勇者");
        assert_eq!(doc.names.switches[&1], "Gate");
        assert_eq!(doc.names.variables[&1], "Score");
        assert_eq!(doc.metadata.playtime_frames, 600);
        assert_eq!(doc.metadata.gold, 35);
        assert_eq!(doc.actors.len(), 1);
        assert_eq!(doc.actors[0].name, "Iris");
        assert_eq!(doc.actors[0].mp, 21);
        assert_eq!(doc.actors[0].attack, 3);
        assert_eq!(doc.inventory.items[&5], 2);
        assert!(doc.switches[&1]);
        assert_eq!(doc.encode().unwrap(), bytes);
        doc.metadata.gold = 42;
        doc.metadata.steps = 456;
        doc.actors[0].name = "Fern".into();
        doc.actors[0].exp = 3000;
        doc.actors[0].agility = -10;
        doc.actors[0].mp = 12;
        doc.inventory.items.remove(&5);
        doc.inventory.items.insert(7, 4);
        doc.switches.insert(1, false);
        doc.switches.insert(5, true);
        doc.variables.insert(1, Variable::Number(999.into()));
        doc.variables.insert(2, Variable::String("village".into()));
        let edited = doc.encode().unwrap();
        if engine == Engine::XP {
            let streams = marshal_rs::load_many(&edited).unwrap();
            let registry = marshal_rs::ValueRef::root(&streams[5]);
            let actor = registry.get("data").unwrap().at(1).unwrap();
            assert_eq!(actor.get("exp").unwrap().as_i64(), Some(3000));
        }
        let reopened = SaveDocument::decode(engine, &edited).unwrap();
        assert_eq!(reopened.actors, doc.actors);
        assert_eq!(reopened.variables, doc.variables);
        assert_eq!(reopened.metadata, doc.metadata);
        assert_eq!(reopened.switches, doc.switches);
        assert_eq!(reopened.inventory, doc.inventory);
    }
}

// Independent LCF fixture. Only the gold field expands when edited; its
// enclosing inventory chunk must grow while the neighboring bytes stay intact.
fn lsd(edited: bool) -> Vec<u8> {
    let mut bytes = b"\x0bLcfSaveData".to_vec();
    let mut system = vec![11, 2, 0x84, 0x58, 31, 1, 2, 32, 2, 1, 0, 33, 1, 2, 34, 8];
    system.extend(if edited {
        (-4000i32).to_le_bytes()
    } else {
        42i32.to_le_bytes()
    });
    system.extend([0xff, 0xff, 0xff, 0xff, 90, 3, 7, 8, 9, 0]);
    let actors = vec![
        1, 3, 1, 3, b'A', b'n', b'n', 31, 1, 7, 32, 1, 99, 41, 1, 2, 42, 1, 4, 44, 1, 3, 71, 1, 77,
        72, 1, 22, 95, 2, 0, 255, 0,
    ];
    let mut inventory = vec![
        1, 1, 1, 2, 2, 3, 0, 11, 1, 2, 12, 4, 5, 0, 1, 1, 13, 2, 2, 9, 14, 2, 1, 4, 21,
    ];
    if edited {
        inventory.extend([3, 0x86, 0x8d, 0x20]);
    } else {
        inventory.extend([1, 35]);
    }
    inventory.extend([42, 1, 80, 0]);
    for (id, data) in [
        (101, system),
        (108, actors),
        (109, inventory),
        (110, vec![255, 0, 42]),
    ] {
        bytes.extend([id, data.len() as u8]);
        bytes.extend(data);
    }
    bytes
}

#[test]
fn lcf_preserves_unknown_chunks_and_recomputes_lengths() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Save01.lsd");
    fs::write(&path, lsd(false)).unwrap();
    let mut doc = SaveDocument::open(path).unwrap();
    assert_eq!(doc.engine, Engine::Rpg2000_2003);
    assert_eq!(doc.metadata.gold, 35);
    assert_eq!(doc.metadata.steps, 80);
    assert_eq!(doc.metadata.playtime_frames, 600);
    assert_eq!(doc.inventory.items[&257], 9);
    assert_eq!(doc.actors[0].name, "Ann");
    assert_eq!(doc.actors[0].hp, 77);
    assert_eq!(doc.variables[&2], Variable::Number((-1).into()));
    assert!(doc.switches[&1]);
    assert_eq!(doc.encode().unwrap(), lsd(false));
    doc.metadata.gold = 100000;
    doc.variables.insert(1, Variable::Number((-4000).into()));
    assert_eq!(doc.encode().unwrap(), lsd(true));
    doc.actors[0].mp = 300;
    doc.actors[0].defense = -15;
    doc.inventory.items.remove(&5);
    doc.inventory.items.insert(333, 7);
    doc.switches.insert(2, true);
    let out = doc.encode().unwrap();
    assert!(out.windows(4).any(|s| s == [14, 2, 4, 0]));
    let reopened = SaveDocument::decode(doc.engine, &out).unwrap();
    assert_eq!(reopened.actors, doc.actors);
    assert_eq!(reopened.inventory, doc.inventory);
    assert_eq!(reopened.switches, doc.switches);
    doc.variables
        .insert(2, Variable::String("unsupported".into()));
    assert!(doc.encode().is_err());
}

#[test]
fn truncated_classic_saves_are_rejected() {
    for (engine, bytes) in [(Engine::VXAce, ACE), (Engine::Rpg2000_2003, &lsd(false))] {
        assert!(SaveDocument::decode(engine, &bytes[..bytes.len() - 1]).is_err());
    }
}

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../reference/samples")
        .join(name)
}

fn round_trip(doc: &SaveDocument) {
    let serialized = serde_json::to_vec(doc).unwrap();
    let restored: SaveDocument = serde_json::from_slice(&serialized).unwrap();
    assert_eq!(&restored, doc);
    let reopened = SaveDocument::decode(doc.engine, &restored.encode().unwrap()).unwrap();
    assert_eq!(reopened.encoding, doc.encoding);
    assert_eq!(reopened.raw, doc.raw);
}

#[test]
fn mv_round_trip_preserves_json_ex() {
    let mut doc = SaveDocument::open(sample("file1.rpgsave")).unwrap();
    doc.names = Names::load(sample("mv_data")).unwrap();
    assert_eq!(doc.engine, Engine::MV);
    assert_eq!(doc.encoding, Encoding::LzBase64);
    assert_eq!(doc.metadata.gold, 1_500_000);
    assert_eq!(doc.metadata.playtime_frames, 8087);
    assert_eq!(doc.metadata.playtime_seconds(), 134);
    assert_eq!(doc.actors[0].id, 50);
    assert_eq!(doc.actors[0].name, "Hero");
    assert_eq!(doc.actors[0].hp, 450);
    assert_eq!(doc.inventory.items[&4], 1);
    assert!(doc.switches[&1]);
    assert_eq!(
        doc.variables[&10],
        Variable::String("Before Convenience Store".into())
    );
    round_trip(&doc);
}

#[test]
fn mz_round_trip_and_real_database() {
    let mut doc = SaveDocument::open(sample("file1.rmmzsave")).unwrap();
    doc.names = Names::load(sample("mz_data")).unwrap();
    assert_eq!(doc.engine, Engine::MZ);
    assert_eq!(doc.encoding, Encoding::ZlibUtf8);
    assert_eq!(doc.metadata.gold, 241268);
    assert_eq!(doc.metadata.steps, 78588);
    assert_eq!(doc.metadata.playtime_frames, 6936859);
    assert_eq!(
        doc.actors[0],
        Actor {
            id: 1,
            name: "Akemi".into(),
            level: 28,
            exp: 110343,
            hp: 9999,
            mp: 9999,
            attack: 962133,
            defense: 9808,
            agility: 107985,
            luck: 999878,
        }
    );
    assert_eq!(doc.inventory.items[&2], 1);
    assert_eq!(doc.inventory.weapons[&5], 1);
    assert_eq!(doc.inventory.armors[&2], 2);
    assert_eq!(doc.names.items[&2], "Ladder");
    assert_eq!(doc.names.weapons[&5], "Dragon Blade");
    assert_eq!(doc.names.armors[&2], "Bandolier");
    assert_eq!(doc.names.switches[&1], "Talked to mayor");
    assert_eq!(doc.names.variables[&1], "Lust");
    assert_eq!(doc.variables[&1], Variable::Number(100.into()));
    round_trip(&doc);
}

#[test]
fn edits_only_change_targeted_mv_fields() {
    let mut doc = SaveDocument::open(sample("file1.rpgsave")).unwrap();
    let mut expected = doc.raw.clone();
    doc.metadata.gold = 345;
    expected["party"]["_gold"] = json!(345);
    doc.metadata.steps = 17;
    expected["party"]["_steps"] = json!(17);
    doc.metadata.playtime_frames = 99;
    expected["system"]["_framesOnSave"] = json!(99);
    doc.inventory.items.remove(&4);
    expected["party"]["_items"]
        .as_object_mut()
        .unwrap()
        .remove("4");
    doc.inventory.weapons.insert(5, 2);
    expected["party"]["_weapons"]["5"] = json!(2);
    doc.inventory.armors.insert(7, 3);
    expected["party"]["_armors"]["7"] = json!(3);
    doc.switches.insert(3, false);
    expected["switches"]["_data"]["@a"][3] = json!(false);
    doc.variables.insert(1, Variable::String("冒険 🦀".into()));
    expected["variables"]["_data"]["@a"][1] = json!("冒険 🦀");
    doc.actors[0].exp = 800;
    doc.actors[0].agility = -5;
    let actor = &mut expected["actors"]["_data"]["@a"][50];
    actor["_exp"]["50"] = json!(800);
    actor["_paramPlus"]["@a"][6] = json!(-5);
    doc.raw["plugin"] = json!({"state":[null, 1.25]});
    expected["plugin"] = doc.raw["plugin"].clone();
    let reopened = SaveDocument::decode(Engine::MV, &doc.encode().unwrap()).unwrap();
    assert_eq!(reopened.raw, expected);
}

#[test]
fn mz_edits_survive_all_encodings() {
    let mut doc = SaveDocument::open(sample("file1.rmmzsave")).unwrap();
    doc.actors[0].name = "New name".into();
    doc.actors[0].exp = 7;
    doc.actors[0].attack = -10;
    doc.variables.insert(300, Variable::Number((-12).into()));
    doc.switches.remove(&1);
    doc.raw["_taizeiSaveHeader"]["custom"] = json!("edited");
    for encoding in [Encoding::Zlib, Encoding::ZlibUtf8, Encoding::LzBase64] {
        doc.encoding = encoding;
        let reopened = SaveDocument::decode(Engine::MZ, &doc.encode().unwrap()).unwrap();
        assert_eq!(reopened.encoding, encoding);
        assert_eq!(reopened.actors, doc.actors);
        assert_eq!(reopened.variables, doc.variables);
        assert_eq!(reopened.switches, doc.switches);
        assert_eq!(reopened.raw["actors"]["_data"][1]["_exp"]["7"], 7);
        assert_eq!(reopened.raw["_taizeiSaveHeader"]["custom"], "edited");
    }
}

#[test]
fn discovers_partial_databases_in_all_layouts() {
    for layout in ["data", "www/data", "resources/data"] {
        let root = tempfile::tempdir().unwrap();
        let saves = root.path().join("save");
        fs::create_dir(&saves).unwrap();
        let save = saves.join("file1.rpgsave");
        fs::copy(sample("file1.rpgsave"), &save).unwrap();
        assert_eq!(SaveDocument::open(&save).unwrap().names, Names::default());
        let data = root.path().join(layout);
        fs::create_dir_all(&data).unwrap();
        fs::write(
            data.join("Items.json"),
            "\u{feff}[null,{\"id\":4,\"name\":\"Potion\",\"description\":\"回復\"}]",
        )
        .unwrap();
        fs::write(
            data.join("Actors.json"),
            r#"[null,{"id":50,"name":"勇者"}]"#,
        )
        .unwrap();
        fs::write(
            data.join("System.json"),
            r#"{"switches":["","Door"],"variables":["","Count"]}"#,
        )
        .unwrap();
        let doc = SaveDocument::open(save).unwrap();
        assert_eq!(doc.names.items[&4], "Potion");
        assert_eq!(doc.names.actors[&50], "勇者");
        assert_eq!(doc.names.item_descriptions[&4], "回復");
        assert_eq!(doc.actors[0].name, "Hero");
        assert_eq!(doc.names.switches[&1], "Door");
        assert_eq!(doc.names.variables[&1], "Count");
    }
}

#[test]
fn matches_javascript_lz_string() {
    // LZString.compressToBase64 from the JavaScript implementation.
    let bytes = b"N4IgDghgTgLgniAXKA+gcwPYBsAmSCMATAL4A0IAxgK4DOMGAtkiIEmKgXmkAEgfBuABuyMUA===";
    let doc = SaveDocument::decode(Engine::MV, bytes).unwrap();
    assert_eq!(doc.raw, json!({"party":{"_gold":12},"custom":"冒険 🦀"}));
    assert_eq!(doc.encode().unwrap(), bytes);
}

#[test]
fn rejects_malformed_raw_edits() {
    let mut doc = SaveDocument::open(sample("file1.rpgsave")).unwrap();
    doc.raw["party"] = json!("invalid");
    assert!(doc.encode().is_err());
}

#[test]
fn rejects_invalid_inputs() {
    for engine in [Engine::MV, Engine::MZ] {
        for bytes in [b"".as_slice(), b"broken!", &[0xff, 0x03]] {
            assert!(SaveDocument::decode(engine, bytes).is_err());
        }
    }
}
