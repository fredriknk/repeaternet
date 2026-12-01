use std::{fs, path::Path};

use rusqlite::{Connection, params};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{privacy::node_id, run};
use crate::dataset::{Evidence, LinkRecord, NodeRecord, Region};

fn lines<T: DeserializeOwned>(path: &Path) -> Vec<T> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn core_snapshot(path: &Path, host: &str) -> Connection {
    let db = Connection::open(path).unwrap();
    for schema in [
        include_str!("../../../corescope-capture/src/schema.sql"),
        include_str!("../../../corescope-capture/src/watch_schema.sql"),
        include_str!("../../../corescope-capture/src/instance_schema.sql"),
    ] {
        db.execute_batch(schema).unwrap();
    }
    // Start with the legacy layout even after capture adds the optional tables.
    db.execute_batch(
        "DROP TABLE IF EXISTS trace_hops; DROP TABLE IF EXISTS observer_neighbor_reports;",
    )
    .unwrap();
    db.execute("INSERT INTO capture_instance VALUES (1, ?)", [host])
        .unwrap();
    db.execute(
        "INSERT INTO capture_runs(id,endpoint,mode,started_at)
        VALUES (1, ?, 'snapshot', '1970-01-01T00:00:01Z')",
        [host],
    )
    .unwrap();
    db.execute_batch(
        r#"INSERT INTO nodes_snapshot VALUES
           (1,'1970-01-01T00:00:01Z','AA',60.00,10.00,'{"role":"repeater","name":"private-node-name"}'),
           (1,'1970-01-01T00:00:01Z','FF',0,0,'{}'),
           (1,'1970-01-01T00:00:01Z','AB',60.03,10.00,'{}');
           INSERT INTO observers_snapshot VALUES
           (1,'1970-01-01T00:00:01Z','BB',60.01,10.00,'{"nodeRole":"room","radio":"869.617981,62.5,8,8","noise_floor":-113}'),
           (1,'1970-01-01T00:00:01Z','CC',60.02,10.00,'{}'),
           (1,'1970-01-01T00:00:01Z','DD',62.00,10.00,'{}'),
           (1,'1970-01-01T00:00:01Z','EE',60.04,10.00,'{}');"#,
    ).unwrap();
    db
}

#[test]
fn corescope_positions_and_detection_use_packet_hash_activity_and_attribution() {
    let work = tempfile::tempdir().unwrap();
    let snapshots = work.path().join("snapshots");
    let dataset = work.path().join("dataset");
    fs::create_dir(&snapshots).unwrap();
    fs::write(work.path().join("salt.txt"), " test-salt \r\n").unwrap();
    let db_path = snapshots.join("corescope-capture-test.sqlite3");
    let host = "https://one.example.test:8080/base";
    let db = core_snapshot(&db_path, host);
    let insert = |hash: &str, observer: &str, first: i64, seen: i64, resolved: &str| {
        db.execute(
            "INSERT INTO observations(endpoint, packet_id, observation_key, packet_hash, observer_id,
                    first_seen, timestamp, rssi, snr, path_prefixes, resolved_path, direction,
                    route_type)
             VALUES (?1, (SELECT count(*) + 1 FROM observations), 'rx', ?2, ?3,
                   strftime('%Y-%m-%dT%H:%M:%fZ', ?4/1000.0, 'unixepoch'),
                   strftime('%Y-%m-%dT%H:%M:%fZ', ?5/1000.0, 'unixepoch'),
                   -100, -5, '[\"aa\"]', ?6, 'rx', 1)",
             params![host, hash, observer, first, seen, resolved],
        ).unwrap();
    };
    for i in 0..22 {
        let hash = format!("packet-{i}");
        let ms = 150_000 + i * 1000;
        insert(&hash, "BB", ms, ms, r#"["AA"]"#);
        insert(&hash, "bb", ms + 500, ms + 500, r#"["aa"]"#);
    }
    insert("packet-0", "BB", 150_000, 150_500, r#"["AB"]"#);
    // The activity edge is exactly +120 s from the first sighting. This
    // receiver's unresolved copy for packet-0 makes that opportunity ambiguous.
    insert("packet-0", "CC", 150_000, 270_000, "[null]");
    insert("far-active", "DD", 151_000, 151_000, "[null]");
    insert("near-inactive", "EE", 10_000, 10_000, "[null]");
    insert("incomplete", "BB", 152_000, 152_000, r#"[null,"AA"]"#);
    db.execute(
        "UPDATE observations SET path_prefixes = '[\"ab\",\"aa\"]'
                WHERE packet_hash = 'incomplete'",
        [],
    )
    .unwrap();
    // Zero-hop copy of the same hash does not double-count the opportunity.
    // This advert arrives after all but one of the measured receptions.
    insert("packet-21", "BB", 171_000, 172_000, "[]");
    db.execute(
        "UPDATE observations SET path_prefixes = '[]', sender_pubkey = 'aa',
                    advert_lat = 60.04, advert_lon = 10 WHERE timestamp LIKE '%02:52.000Z'",
        [],
    )
    .unwrap();
    insert("self", "AA", 150_000, 150_000, r#"["aa"]"#);
    drop(db);
    drop(core_snapshot(
        &snapshots.join("corescope-capture-other.sqlite3"),
        "https://two.example.test",
    ));

    let before = fs::read(db_path).unwrap();
    run(&snapshots, &dataset).unwrap();
    let links: Vec<LinkRecord> = lines(&dataset.join("links.jsonl"));
    let measured = links
        .iter()
        .find(|l| {
            l.evidence == Evidence::CorescopeLastHop
                && l.tx.node == node_id("test-salt", "corescope", "AA")
        })
        .unwrap();
    let silence = links
        .iter()
        .find(|l| l.evidence == Evidence::CorescopeNonDetection)
        .unwrap();
    let zero_hop = links
        .iter()
        .find(|l| l.evidence == Evidence::CorescopeZeroHop)
        .unwrap();
    assert_eq!(links.len(), 4);
    let second_relay = links
        .iter()
        .find(|l| l.tx.node == node_id("test-salt", "corescope", "AB"))
        .unwrap();
    assert_eq!(second_relay.n, 1);
    assert_eq!(second_relay.detection.as_ref().unwrap().heard, 1);
    assert_eq!(second_relay.detection.as_ref().unwrap().opportunities, 1);
    assert_eq!(measured.source, "corescope:one.example.test");
    assert_eq!(measured.region, Region::Norway);
    assert_eq!(measured.n, 45);
    assert_eq!(measured.first_ms, Some(150_000));
    assert_eq!(measured.last_ms, Some(171_500));
    assert_eq!(measured.signal_dbm.as_ref().unwrap().n, 45);
    assert_eq!(measured.tx.lat, 60.0);
    assert_eq!(measured.tx.pos_source, "node_snapshot");
    assert!(measured.tx.flags.contains(&"moved".to_owned()));
    assert_eq!(measured.rx.role.as_deref(), Some("room"));
    assert_eq!(measured.radio.bw_khz, Some(62.5));
    assert_eq!(measured.radio.tx_power_dbm, None);
    assert_eq!(measured.detection.as_ref().unwrap().opportunities, 22);
    assert_eq!(measured.detection.as_ref().unwrap().heard, 22);
    assert_eq!(zero_hop.tx.pos_source, "advert");
    assert!(zero_hop.detection.is_none());
    assert_eq!(silence.n, 0);
    assert_eq!(silence.rx.node, node_id("test-salt", "corescope", "CC"));
    assert_eq!(silence.detection.as_ref().unwrap().heard, 0);
    assert_eq!(silence.detection.as_ref().unwrap().opportunities, 21);
    assert_eq!(silence.last_ms, None);
    assert!(silence.signal_dbm.is_none());

    let nodes: Vec<NodeRecord> = lines(&dataset.join("nodes.jsonl"));
    let same_node: Vec<_> = nodes
        .iter()
        .filter(|n| n.node == measured.tx.node)
        .collect();
    assert_eq!(same_node.len(), 2);
    assert_eq!(same_node[0].lat, Some(60.04));
    assert_eq!(same_node[0].position_count, 2);
    assert_eq!(
        nodes
            .iter()
            .find(|n| n.node == measured.rx.node)
            .unwrap()
            .noise_floor_dbm,
        Some(-113.)
    );
    let default = nodes
        .iter()
        .find(|n| n.node == node_id("test-salt", "corescope", "FF"))
        .unwrap();
    assert_eq!(default.lat, None);
    assert!(default.flags.contains(&"default_position".to_owned()));

    let outputs = ["links.jsonl", "nodes.jsonl", "summary.json"].map(|name| dataset.join(name));
    let first_bytes = outputs.each_ref().map(|path| fs::read(path).unwrap());
    assert!(!String::from_utf8_lossy(&first_bytes[1]).contains("private-node-name"));
    run(&snapshots, &dataset).unwrap();
    assert_eq!(first_bytes, outputs.map(|path| fs::read(path).unwrap()));
    assert_eq!(
        before,
        fs::read(snapshots.join("corescope-capture-test.sqlite3")).unwrap()
    );
    assert_eq!(fs::read_dir(&dataset).unwrap().count(), 3);
}

#[test]
fn meshtastic_quality_and_radios_use_capture_evidence() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../../../meshtastic-capture/src/schema.sql"))
        .unwrap();
    db.execute_batch(
        "INSERT INTO meshtastic_instance VALUES (1, 'mesh.example.test');
         INSERT INTO positions VALUES
             (1, 0,      60,    10, 100, 14, null, 'test'),
             (1, 200000, 60.01, 10, 200, 16, null, 'test'),
             (2, 100000, 60.04, 10, null, 32, 0.5, 'test'),
             (3, 0,      60.06, 10, null, null, null, 'test'),
             (4, 0,      60.06, 10, null, null, null, 'test'),
             (5, 0,      60.06, 10, null, null, null, 'test'),
             (6, 0,      60.06001, 10, null, null, null, 'test'),
             (7, 0,      50,    10, null, null, null, 'test');
         INSERT INTO radios(node,observed_ms,region,modem_preset,sf,firmware,role,tx_power_dbm,old_neighbor_firmware) VALUES
             (1, 0, 'EU_868', 'NarrowFast', null, null, '2', 20, 0),
             (2, 100000, 'EU_868', 'LongFast', 10, '2.2.0', 'CLIENT', 27, 1),
             (2, 200000, 'EU_868', 'LongFast', 10, '2.4.0', 'CLIENT', 27, 0);
         INSERT INTO measurements (source,observation_id,upstream_id,seen_ms,tx,rx,evidence,
                                   snr_db,rssi_dbm,hop_start,hop_limit,relay_state,via_mqtt,region,provenance)
         VALUES
             ('mesh.example.test','a','a',120000,1,2,'gateway_rx',-6,-112,3,2,null,1,'EU_868','fixture'),
             ('mesh.example.test','b','b',125000,1,2,'neighbor',-8,null,null,null,null,null,null,'fixture'),
             ('mesh.example.test','c','c',125000,1,2,'traceroute_towards',4,null,null,null,null,null,null,'fixture'),
             ('mesh.example.test','d','d',130000,1,2,'traceroute_back',8,null,null,null,null,null,null,'fixture'),
             ('mesh.example.test','e','e',125000,3,4,'neighbor',0,null,null,null,null,null,null,'fixture'),
             ('mesh.example.test','f','f',125000,1,7,'neighbor',-7,null,null,null,null,null,null,'fixture'),
             ('mesh.example.test','g','g',125000,3,6,'gateway_rx',-7,-100,null,null,null,null,null,'fixture'),
             ('mesh.example.test','h','h',125000,null,4,'gateway_rx',-7,-100,1,0,'relayed',null,null,'fixture'),
             ('mesh.example.test','i','i',225000,2,1,'gateway_rx',-7,-100,3,3,null,null,null,'fixture');",
    ).unwrap();
    let source = super::meshtastic::read(&db, "salt").unwrap();
    assert_eq!(source.counts["measurements_missing_transmitter"], 1);
    let quality = super::quality::PositionQuality::from_sources(std::slice::from_ref(&source));
    let (links, nodes) =
        source.records(&repeaternet_providers::sources::Coverage::Global, &quality);
    let id = |raw| node_id("salt", "meshtastic", raw);
    let gateway = links
        .iter()
        .find(|l| l.evidence == Evidence::MeshtasticGatewayRx && l.tx.node == id("1"))
        .unwrap();
    assert_eq!(gateway.tx.lat, 60.01);
    assert_eq!(gateway.tx.altitude_m, Some(200.));
    assert_eq!(gateway.rx.pos_precision_m, Some(0.5));
    assert_eq!(gateway.tx.role.as_deref(), Some("router"));
    assert_eq!(gateway.rx.role.as_deref(), Some("client"));
    assert_eq!(gateway.radio.sf, Some(7));
    assert_eq!(gateway.radio.bw_khz, Some(62.5));
    assert_eq!(gateway.radio.tx_power_dbm, Some(20.));
    assert_eq!(gateway.radio.field_basis["bw_khz"], "preset_default");
    assert_eq!(gateway.radio.field_basis["lora_region"], "measurement");
    assert_eq!(
        gateway.flags,
        ["few_samples", "radio_mismatch", "relayed", "via_mqtt"]
    );
    assert_eq!(gateway.tx.flags, ["coarse_position", "moved"]);
    let neighbors: Vec<_> = links
        .iter()
        .filter(|l| l.evidence == Evidence::MeshtasticNeighbor)
        .collect();
    assert_eq!(neighbors.len(), 3);
    assert!(
        neighbors
            .iter()
            .all(|l| l.flags.contains(&"mqtt_suspect".into()))
    );
    assert_eq!(
        neighbors
            .iter()
            .filter(|l| l.flags.contains(&"over_300km".into()))
            .count(),
        1
    );
    let traceroute = links
        .iter()
        .find(|l| l.evidence == Evidence::MeshtasticTraceroute)
        .unwrap();
    assert_eq!(traceroute.n, 2);
    assert_eq!(traceroute.snr_db.as_ref().unwrap().median, 6.);
    assert!(traceroute.rssi_dbm.is_none());
    assert!(!traceroute.flags.contains(&"mqtt_suspect".into()));
    for (raw, expected) in [
        (
            "3",
            vec![
                "default_position",
                "duplicate_position",
                "unknown_precision",
            ],
        ),
        ("6", vec!["duplicate_position", "unknown_precision"]),
    ] {
        assert_eq!(
            nodes.iter().find(|n| n.node == id(raw)).unwrap().flags,
            expected
        );
    }
    let direct = links
        .iter()
        .find(|l| l.evidence == Evidence::MeshtasticGatewayRx && l.tx.node == id("2"))
        .unwrap();
    assert!(!direct.flags.contains(&"relayed".into()));
    let unconfirmed = links
        .iter()
        .find(|l| l.evidence == Evidence::MeshtasticGatewayRx && l.tx.node == id("3"))
        .unwrap();
    assert!(unconfirmed.flags.contains(&"relayed".into()));
}

#[test]
fn extraction_keeps_existing_dataset_if_a_snapshot_cannot_be_read() {
    let work = tempfile::tempdir().unwrap();
    let snapshots = work.path().join("snapshots");
    let dataset = work.path().join("dataset");
    fs::create_dir(&snapshots).unwrap();
    fs::create_dir(&dataset).unwrap();
    fs::write(dataset.join("summary.json"), "{}").unwrap();
    fs::write(
        snapshots.join("meshtastic-capture-broken.sqlite3"),
        "broken",
    )
    .unwrap();
    assert!(run(&snapshots, &dataset).is_err());
    assert_eq!(
        lines::<Value>(&dataset.join("summary.json")),
        [serde_json::json!({})]
    );
}

#[test]
fn corescope_attributes_only_flood_routes_and_flags_suspect_links() {
    let work = tempfile::tempdir().unwrap();
    let snapshots = work.path().join("snapshots");
    let dataset = work.path().join("dataset");
    fs::create_dir(&snapshots).unwrap();
    fs::write(work.path().join("salt.txt"), "salt").unwrap();
    let host = "https://routes.example.test";
    let db = core_snapshot(&snapshots.join("corescope-capture-routes.sqlite3"), host);
    // (hash, observer, rssi, prefixes, resolved, route type)
    let rows = [
        // Flood, two-byte prefix, AA -> BB (about 1.1 km): attributed.
        ("h1", "BB", -100.0, r#"["aaaa"]"#, r#"["AA"]"#, 1),
        // Direct route: the path is the route ahead, so not attributed.
        ("h2", "CC", -100.0, r#"["aaaa"]"#, r#"["AA"]"#, 2),
        // Flood, one-byte prefix, AA -> EE.
        ("h3", "EE", -100.0, r#"["aa"]"#, r#"["AA"]"#, 1),
        // Flood, AA -> DD (about 222 km) at -40 dBm: impossible over free space.
        ("h4", "DD", -40.0, r#"["aaaa"]"#, r#"["AA"]"#, 0),
    ];
    // A zero-hop advert is direct-routed with an empty path; its sender transmitted.
    db.execute(
        "INSERT INTO observations(endpoint, packet_id, observation_key, packet_hash, observer_id,
                first_seen, timestamp, rssi, snr, path_prefixes, resolved_path, direction,
                route_type, sender_pubkey)
         VALUES (?1, 99, 'rx', 'h5', 'BB', '1970-01-01T00:00:10Z', '1970-01-01T00:00:10Z',
               -90, 5, '[]', '[]', 'rx', 2, 'AA')",
        params![host],
    )
    .unwrap();
    for (i, (hash, observer, rssi, prefixes, resolved, route)) in rows.into_iter().enumerate() {
        db.execute(
            "INSERT INTO observations(endpoint, packet_id, observation_key, packet_hash, observer_id,
                    first_seen, timestamp, rssi, snr, path_prefixes, resolved_path, direction,
                    route_type)
             VALUES (?1, ?2, 'rx', ?3, ?4, '1970-01-01T00:00:10Z', '1970-01-01T00:00:10Z',
                   ?5, 5, ?6, ?7, 'rx', ?8)",
            params![host, i as i64 + 1, hash, observer, rssi, prefixes, resolved, route],
        )
        .unwrap();
    }
    drop(db);
    run(&snapshots, &dataset).unwrap();
    let all: Vec<LinkRecord> = fs::read_to_string(dataset.join("links.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        all.iter()
            .filter(|link| link.evidence == Evidence::CorescopeZeroHop)
            .count(),
        1,
        "a direct-routed zero-hop advert is attributed to its sender"
    );
    let links: Vec<_> = all
        .into_iter()
        .filter(|link| link.evidence == Evidence::CorescopeLastHop)
        .collect();
    assert_eq!(
        links.len(),
        3,
        "the direct-route reception is not attributed"
    );
    let flags = |lat: f64| {
        links
            .iter()
            .find(|link| (link.rx.lat - lat).abs() < 1e-9)
            .map(|link| link.flags.clone())
            .unwrap()
    };
    assert!(!flags(60.01).contains(&"short_relay_prefix".to_string()));
    assert!(!flags(60.01).contains(&"implausible_signal".to_string()));
    assert!(!flags(60.01).contains(&"over_100km".to_string()));
    assert!(flags(60.04).contains(&"short_relay_prefix".to_string()));
    assert!(flags(62.00).contains(&"implausible_signal".to_string()));
    assert!(flags(62.00).contains(&"over_100km".to_string()));
    assert!(!flags(62.00).contains(&"over_300km".to_string()));
}

#[test]
fn corescope_extracts_flood_trace_and_observer_report_evidence() {
    let work = tempfile::tempdir().unwrap();
    let snapshots = work.path().join("snapshots");
    let dataset = work.path().join("dataset");
    fs::create_dir(&snapshots).unwrap();
    fs::write(work.path().join("salt.txt"), "salt").unwrap();
    let host = "https://meshview.example.test";
    let primary = snapshots.join("corescope-capture-meshview.example.test.sqlite3");
    let db = core_snapshot(&primary, host);
    db.execute_batch(
        r#"
        INSERT INTO nodes_snapshot VALUES
          (1,'1970-01-01T00:00:01Z','11112222',60.06,10,'{}'),
          (1,'1970-01-01T00:00:01Z','11223344',50,10,'{}'),
          (1,'1970-01-01T00:00:01Z','22334455',60.09,10,'{}'),
          (1,'1970-01-01T00:00:01Z','22445566',51,10,'{}'),
          (1,'1970-01-01T00:00:01Z','33334455',60.11,10,'{}'),
          (1,'1970-01-01T00:00:01Z','33336677',60.12,10,'{}'),
          (1,'1970-01-01T00:00:01Z','44445555',62.1,10,'{}'),
          (1,'1970-01-01T00:00:01Z','11119999',0,0,'{}');
        INSERT INTO observers_snapshot VALUES
          (1,'1970-01-01T00:00:01Z','44445555',62.1,10,
           '{"radio":"869.617981,62.5,8,8","noise_floor":-80}');
        CREATE TABLE trace_hops (
          endpoint TEXT NOT NULL, packet_id INTEGER NOT NULL, packet_hash TEXT NOT NULL,
          observer_id TEXT, timestamp TEXT NOT NULL, hash_size INTEGER NOT NULL,
          path_hashes TEXT NOT NULL, snr_values TEXT NOT NULL,
          PRIMARY KEY (endpoint, packet_id)) WITHOUT ROWID;
        INSERT INTO trace_hops VALUES
          ('test',1,'t1','BB','1970-01-01T00:00:10Z',1,'["11","22","bb"]','[90,-7,4]'),
          ('test',2,'t2','BB','1970-01-01T00:00:11Z',2,'["1111","2233"]','[99,-6]'),
          ('test',3,'t3','BB','1970-01-01T00:00:12Z',1,'["22","33"]','[99,-4]'),
          ('test',4,'t4',NULL,'1970-01-01T00:00:13Z',-1,'["11","bb"]','[99,2]');
        CREATE TABLE observer_neighbor_reports (
          endpoint TEXT NOT NULL, observer_id TEXT NOT NULL, received_at TEXT NOT NULL,
          reported_at TEXT, neighbor_pubkey TEXT NOT NULL, snr REAL, heard_secs_ago INTEGER,
          status TEXT, PRIMARY KEY (endpoint, observer_id, received_at, neighbor_pubkey)) WITHOUT ROWID;
        INSERT INTO observer_neighbor_reports VALUES
          ('test','BB','1970-01-01T00:00:15Z','1970-01-01T00:00:13Z','11112222',-3,2,NULL),
          ('test','bb','1970-01-01T00:00:16Z',NULL,'11112222',1,2,NULL),
          ('test','BB','1970-01-01T00:00:17Z',NULL,'unknown-key',2,0,NULL),
          ('test','BB','1970-01-01T00:00:18Z',NULL,'11112222',NULL,0,NULL);
        "#,
    ).unwrap();
    for (i, hash, prefixes, path, route, payload) in [
        (
            1,
            "relay",
            r#"["1111","2233","4444"]"#,
            r#"["11112222","22334455","44445555"]"#,
            0,
            4,
        ),
        (
            2,
            "relay",
            r#"["1111","2233"]"#,
            r#"["11112222","22334455"]"#,
            1,
            4,
        ),
        (
            3,
            "short",
            r#"["11","2233"]"#,
            r#"["11112222","22334455"]"#,
            1,
            0,
        ),
        (
            4,
            "ambiguous",
            r#"["1111","3333"]"#,
            r#"["11112222","33334455"]"#,
            1,
            0,
        ),
        (
            5,
            "mismatch",
            r#"["1111","1122"]"#,
            r#"["11112222","22334455"]"#,
            1,
            0,
        ),
        (
            6,
            "direct",
            r#"["2233","1111"]"#,
            r#"["22334455","11112222"]"#,
            2,
            4,
        ),
    ] {
        db.execute(
            "INSERT INTO observations(endpoint, packet_id, observation_key, packet_hash,
                observer_id, first_seen, timestamp, path_prefixes, resolved_path, direction,
                route_type, payload_type, sender_pubkey, rssi, snr)
             VALUES (?1, ?2, 'rx', ?3, 'BB', '1970-01-01T00:00:10Z', '1970-01-01T00:00:10Z',
                     ?4, ?5, 'rx', ?6, ?7, 'AA', -100, 0)",
            params![host, i, hash, prefixes, path, route, payload],
        )
        .unwrap();
    }
    drop(db);
    let secondary = snapshots.join("corescope-capture-other.sqlite3");
    fs::copy(&primary, &secondary).unwrap();
    let db = Connection::open(secondary).unwrap();
    db.execute(
        "UPDATE capture_instance SET base_url = 'https://other.example.test'",
        [],
    )
    .unwrap();
    // The same TRACE packet has a repeated directed pair at a different hop index.
    db.execute_batch(
        r#"INSERT INTO trace_hops VALUES
            ('test', 5, 't5', 'BB', '1970-01-01T00:00:14Z', 2,
             '["1111","2233","1111","2233"]', '[90,-5,-4,-3]');"#,
    )
    .unwrap();
    drop(db);
    run(&snapshots, &dataset).unwrap();
    let links: Vec<LinkRecord> = lines(&dataset.join("links.jsonl"));
    let id = |raw| node_id("salt", "corescope", raw);
    let find = |evidence, tx, rx| {
        links
            .iter()
            .find(|l| l.evidence == evidence && l.tx.node == id(tx) && l.rx.node == id(rx))
            .unwrap()
    };
    let relay = Evidence::CorescopeRelayHop;
    assert_eq!(links.iter().filter(|l| l.evidence == relay).count(), 3);
    let origin = find(relay, "AA", "11112222");
    let middle = find(relay, "11112222", "22334455");
    let hosts = [
        "corescope:meshview.example.test",
        "corescope:other.example.test",
    ];
    for link in [origin, middle] {
        assert_eq!(link.n, 1);
        assert!(link.snr_db.is_none() && link.rssi_dbm.is_none() && link.signal_dbm.is_none());
        assert_eq!(link.detection.as_ref().unwrap().heard, 1);
        assert_eq!(link.detection.as_ref().unwrap().opportunities, 0);
        assert_eq!(link.radio.field_basis["sf"], "instance_observer_radio_mode");
        assert_eq!(link.region, Region::Norway);
        assert_eq!(link.witness_sources, hosts);
    }
    let distant = find(relay, "22334455", "44445555");
    assert!(
        distant
            .flags
            .iter()
            .any(|flag| flag == "implausible_distance")
    );
    assert_eq!(distant.radio.field_basis["sf"], "observer_snapshot");
    let reception = find(Evidence::CorescopeLastHop, "44445555", "BB");
    assert_eq!(reception.n, 1);
    assert_eq!(reception.witness_sources, hosts);
    let trace = find(Evidence::CorescopeTraceHop, "11112222", "22334455");
    assert_eq!(trace.snr_db.as_ref().unwrap().median, -5.5);
    assert_eq!(trace.n, 4);
    assert_eq!(trace.source, "corescope:other.example.test");
    assert_eq!(trace.witness_sources, hosts);
    let trace_into_observer = find(Evidence::CorescopeTraceHop, "22334455", "BB");
    assert_eq!(trace_into_observer.snr_db.as_ref().unwrap().median, 4.0);
    assert_eq!(trace_into_observer.receiver_noise_floor_dbm, Some(-113.0));
    let report = find(Evidence::CorescopeNeighborReport, "11112222", "BB");
    assert_eq!(report.n, 2);
    assert_eq!(report.snr_db.as_ref().unwrap().median, -1.0);
    assert_eq!(report.first_ms, Some(11_000));
    assert_eq!(report.last_ms, Some(14_000));
    assert_eq!(report.source, "corescope:meshview.example.test");
    assert_eq!(report.witness_sources, hosts);
    let summary: Value =
        serde_json::from_slice(&fs::read(dataset.join("summary.json")).unwrap()).unwrap();
    let counts = &summary["sources"][0]["input_counts"];
    assert_eq!(counts["relay_one_byte_prefix"], 1);
    assert_eq!(counts["relay_ambiguous_prefix"], 1);
    assert_eq!(counts["relay_unresolved"], 1);
    assert_eq!(counts["trace_unresolved"], 1);
    assert_eq!(counts["trace_invalid_route"], 1);
    assert_eq!(counts["neighbor_report_invalid_time_or_snr"], 1);
    assert!(
        !fs::read_to_string(dataset.join("links.jsonl"))
            .unwrap()
            .contains("11112222")
    );
}

#[test]
fn corescope_pools_opportunities_and_accepts_attribution_from_either_host() {
    let work = tempfile::tempdir().unwrap();
    let snapshots = work.path().join("snapshots");
    let dataset = work.path().join("dataset");
    fs::create_dir(&snapshots).unwrap();
    fs::write(work.path().join("salt.txt"), "salt").unwrap();
    for host in ["a.example.test", "b.example.test"] {
        let url = format!("https://{host}");
        let db = core_snapshot(
            &snapshots.join(format!("corescope-capture-{host}.sqlite3")),
            &url,
        );
        db.execute_batch(
            r#"INSERT INTO nodes_snapshot VALUES
                (1,'1970-01-01T00:00:01Z','aabb',60.12,10,'{}'),
                (1,'1970-01-01T00:00:01Z','ccdd',60.13,10,'{}');
               INSERT INTO observers_snapshot VALUES
                (1,'1970-01-01T00:00:01Z','fafa',60.14,10,'{}');"#,
        )
        .unwrap();
        let insert = |hash: &str, rx: &str, path: &str, prefixes: &str, sender: Option<&str>| {
            db.execute(
                "INSERT INTO observations(endpoint, packet_id, observation_key, packet_hash, observer_id,
                        first_seen, timestamp, rssi, snr, path_prefixes, resolved_path, direction,
                        route_type, sender_pubkey)
                 VALUES (?1, (SELECT count(*) + 1 FROM observations), 'rx', ?2, ?3,
                        '1970-01-01T00:00:10Z', '1970-01-01T00:00:10Z', -100, 0, ?4, ?5, 'rx', 1, ?6)",
                params![url, hash, rx, prefixes, path, sender],
            ).unwrap();
        };
        for i in 0..22 {
            // The same zero-hop observation is uploaded to both hosts.
            insert(&format!("packet-{i}"), "BB", "[]", "[]", Some("aabb"));
        }
        for rx in ["CC", "EE"] {
            insert("activity", rx, "[null]", r#"["ccdd"]"#, None);
        }
        if host.starts_with('a') {
            // Host A captures a repeat that host B does not record.
            insert("packet-0", "BB", "[]", "[]", Some("aabb"));
            // Only host A hears this pair. Host B has 22 apparent misses.
            insert("packet-0", "CC", "[]", "[]", Some("aabb"));
            // Confirm a different pair via a flood hop, with no direct RX row.
            insert(
                "flood",
                "BB",
                r#"["aabb","ccdd"]"#,
                r#"["aabb","ccdd"]"#,
                None,
            );
        } else {
            db.execute_batch(
                r#"UPDATE nodes_snapshot SET lat = 60.032 WHERE pubkey = 'AB';
                   CREATE TABLE trace_hops (
                     endpoint TEXT, packet_id INTEGER, packet_hash TEXT, timestamp TEXT,
                     hash_size INTEGER, path_hashes TEXT, snr_values TEXT);
                   INSERT INTO trace_hops VALUES
                    ('test',1,'trace','1970-01-01T00:00:10Z',2,'["aabb","fafa"]','[0,-4]');"#,
            )
            .unwrap();
        }
        // The flood receiver is an active observer on both hosts.
        insert("activity", "ccdd", "[null]", r#"["aabb"]"#, None);
        insert("activity", "fafa", "[null]", r#"["aabb"]"#, None);
        // Distinct packets seen at inconsistent transmitter positions stay
        // available as separate records for profile selection.
        insert(host, "DD", r#"["AB"]"#, r#"["ab"]"#, None);
    }
    run(&snapshots, &dataset).unwrap();
    let links: Vec<LinkRecord> = lines(&dataset.join("links.jsonl"));
    let id = |key| node_id("salt", "corescope", key);
    let find = |evidence, tx, rx| {
        links
            .iter()
            .find(|l| l.evidence == evidence && l.tx.node == id(tx) && l.rx.node == id(rx))
    };
    let zero = find(Evidence::CorescopeZeroHop, "aabb", "BB").unwrap();
    assert_eq!(zero.n, 23);
    assert_eq!(zero.detection.as_ref().unwrap().heard, 22);
    assert_eq!(zero.detection.as_ref().unwrap().opportunities, 22);
    let heard = find(Evidence::CorescopeZeroHop, "aabb", "CC").unwrap();
    assert_eq!(heard.detection.as_ref().unwrap().heard, 1);
    assert_eq!(heard.detection.as_ref().unwrap().opportunities, 22);
    for rx in ["CC", "ccdd", "fafa"] {
        assert!(find(Evidence::CorescopeNonDetection, "aabb", rx).is_none());
    }
    let silence = find(Evidence::CorescopeNonDetection, "aabb", "EE").unwrap();
    assert_eq!(silence.detection.as_ref().unwrap().opportunities, 22);
    assert_eq!(
        silence.witness_sources,
        ["corescope:a.example.test", "corescope:b.example.test"]
    );
    assert!(find(Evidence::CorescopeTraceHop, "aabb", "fafa").is_some());
    let conflicting: Vec<_> = links
        .iter()
        .filter(|l| {
            l.evidence == Evidence::CorescopeLastHop
                && l.tx.node == id("AB")
                && l.rx.node == id("DD")
        })
        .collect();
    assert_eq!(conflicting.len(), 2);
    assert_eq!(conflicting.iter().map(|l| l.n).sum::<u32>(), 2);
}
