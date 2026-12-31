//! Drives the real program with plain JSON-RPC, as any AI client would.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn hello() -> Value {
    json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } })
}

impl Client {
    fn start() -> Self {
        Self::start_with(&[])
    }

    fn start_with(variables: &[(&str, std::path::PathBuf)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_perspectiva-mcp"))
            // Nothing is written among the settings of the person who runs this.
            .envs(
                ["APPDATA", "XDG_DATA_HOME"]
                    .map(|v| (v, std::env::temp_dir().join("perspectiva-mcp-settings"))),
            )
            .envs(variables.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (input, output) = (
            child.stdin.take().unwrap(),
            BufReader::new(child.stdout.take().unwrap()),
        );
        let mut c = Self {
            child,
            input,
            output,
            id: 0,
        };
        let r = c.request("initialize", hello());
        assert_eq!(r["serverInfo"]["name"], "perspectiva");
        assert!(r["instructions"].as_str().unwrap().contains("Units"));
        writeln!(
            c.input,
            "{}",
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
        )
        .unwrap();
        c
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        writeln!(
            self.input,
            "{}",
            json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params })
        )
        .unwrap();
        loop {
            let mut line = String::new();
            assert!(self.output.read_line(&mut line).unwrap() > 0, "the server left");
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == self.id {
                assert!(v.get("error").is_none(), "{v}");
                return v["result"].clone();
            }
        }
    }

    fn raw(&mut self, tool: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({ "name": tool, "arguments": arguments }))
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let r = self.raw(tool, arguments);
        assert_ne!(r["isError"], true, "{tool}: {r}");
        r["structuredContent"].clone()
    }

    fn refusal(&mut self, tool: &str, arguments: Value) -> String {
        let r = self.raw(tool, arguments);
        assert_eq!(r["isError"], true, "{tool} should refuse: {r}");
        r["content"][0]["text"].as_str().unwrap().to_owned()
    }
}

#[test]
fn every_tool_is_described() {
    let mut c = Client::start();
    let tools = c.request("tools/list", json!({}))["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert!(tools.len() >= 66, "{}", tools.len());
    for t in &tools {
        assert!(t["description"].as_str().unwrap().len() > 20, "{}", t["name"]);
        assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
        assert!(t["annotations"].is_object());
    }
    assert_eq!(
        c.request("prompts/list", json!({}))["prompts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for r in c.request("resources/list", json!({}))["resources"]
        .as_array()
        .unwrap()
    {
        let read = c.request("resources/read", json!({ "uri": r["uri"] }));
        assert!(read["contents"][0]["text"].as_str().unwrap().len() > 100);
    }
}

#[test]
fn an_ai_can_build_draw_check_and_undo() {
    let mut c = Client::start();
    c.call(
        "new_project",
        json!({ "template": "simple_room", "name": "Studio" }),
    );
    c.call("set_volume", json!({ "width": 6.0, "depth": 4.5 }));
    c.call("add_openings", json!({ "openings": [{ "kind": "window", "wall": 1, "offset": 0.5, "width": 1.2, "height": 1.2, "sill": 0.9 }] }));
    let chairs =
        json!({ "objects": [{ "shape": "chair", "position": [2.0, 2.0, 0.0], "size": [0.45, 0.45, 0.9] }] });
    assert_eq!(c.call("add_objects", chairs)["added"], json!(["chair"]));
    let copies = c.call(
        "duplicate_object",
        json!({ "id": "chair", "offset": [0.6, 0.0, 0.0], "count": 2 }),
    );
    assert_eq!(copies["added"], json!(["chair-2", "chair-3"]));
    c.call("update_object", json!({ "id": "chair-3", "rotation": 180.0 }));

    let v = c.call("compose_view", json!({ "view": "two_point", "wall": 0 }));
    assert_eq!(v["finite_vanishing_points"], 2);
    // At 45° the vanishing points are a focal length either side of the centre.
    let report = c.call("drawing_report", json!({}));
    let x = report["vanishing_points"][0]["position"][0].as_f64().unwrap();
    assert!((x.abs() - report["focal_length_mm"].as_f64().unwrap()).abs() < 1e-9);
    let same = c.call("vanishing_point", json!({ "direction": [1.0, 0.0, 0.0] }));
    assert!((same["position"][0].as_f64().unwrap() - x).abs() < 1e-9);

    c.call(
        "set_construction",
        json!({ "level": "complete", "layers": { "hidden": false } }),
    );
    let image = c.raw("render_drawing", json!({ "dpi": 60 }));
    assert_eq!(image["content"][0]["mimeType"], "image/png");
    assert!(image["content"][0]["data"].as_str().unwrap().starts_with("iVBOR"));
    assert!(
        c.call("hand_drawing_guide", json!({}))["steps"]
            .as_array()
            .unwrap()
            .len()
            > 5
    );

    c.call("remove_objects", json!({ "ids": ["chair", "chair-2"] }));
    let ids = c.call("undo", json!({}))["objects"].clone();
    assert_eq!(ids, json!(["chair", "chair-2", "chair-3"]));
}

#[test]
fn mistakes_are_explained_and_change_nothing() {
    let mut c = Client::start();
    let before = c.call("get_project", json!({}));
    assert!(
        c.refusal("set_observer", json!({ "eye_height": -3.0 }))
            .contains("between 0.05 and 100")
    );
    assert!(
        c.refusal("update_object", json!({ "id": "piano" }))
            .contains("piano")
    );
    assert!(
        c.refusal("compose_view", json!({ "view": "one_point", "wall": 7 }))
            .contains("walls are")
    );
    assert!(
        c.refusal("set_volume", json!({ "width": 0.5 }))
            .contains("opening's width")
    );
    assert!(
        c.refusal("load_project", json!({ "json": "{}" }))
            .contains("not a PERSPECTIVA project")
    );
    assert!(c.refusal("undo", json!({})).contains("nothing to undo"));
    assert_eq!(c.call("get_project", json!({})), before);
}

#[test]
fn files_are_written_where_asked_and_never_over_others() {
    let folder = std::env::temp_dir().join(format!("perspectiva-mcp-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = |name: &str| folder.join(name).display().to_string();
    let mut c = Client::start();
    for f in ["svg", "pdf", "dxf", "png"] {
        c.call(
            "export_drawing",
            json!({ "path": file(&format!("a.{f}")), "format": f, "dpi": 72 }),
        );
    }
    let stages = c.call("construction_stages", json!({}))["stages"].clone();
    assert!(stages.as_array().unwrap().iter().all(|s| s["title"].is_string()));
    c.call(
        "export_construction_boards",
        json!({ "path": file("boards.pdf") }),
    );
    let pdf = std::fs::read(folder.join("boards.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    c.call("new_project", json!({ "template": "furnished_room" }));
    let views = c.call("suggest_views", json!({}))["views"].clone();
    c.call("compose_view", views[0]["request"].clone());
    c.call("compose_view", json!({ "view": "two_point", "wall": 1 }));
    let exercise = json!({ "path": file("exercise.pdf"), "exercise": "placing", "object": "sofa" });
    let made = c.call("export_exercise", exercise);
    assert!(made["question"].as_str().unwrap().contains("2,00 m"));
    assert!(
        std::fs::read(folder.join("exercise.pdf"))
            .unwrap()
            .starts_with(b"%PDF-")
    );
    let board = c.raw("render_construction_board", json!({ "board": 2, "dpi": 40 }));
    assert_eq!(board["content"][0]["mimeType"], "image/png");
    assert!(
        c.refusal("render_construction_board", json!({ "board": 99 }))
            .contains("numbered from 1")
    );
    let again = json!({ "path": file("a.svg"), "format": "svg" });
    assert!(c.refusal("export_drawing", again).contains("exists already"));
    assert!(
        c.refusal("export_drawing", json!({ "path": "a.svg", "format": "svg" }))
            .contains("absolute")
    );
    assert!(
        c.refusal(
            "export_drawing",
            json!({ "path": file("a.exe"), "format": "svg" })
        )
        .contains(".svg")
    );

    c.call("new_project", json!({ "template": "simple_room" }));
    let project = file("p.perspectiva.json");
    c.call("save_project", json!({ "path": project }));
    c.call("new_project", json!({ "template": "cube" }));
    assert_eq!(
        c.call("open_project", json!({ "path": project }))["volume"],
        "room"
    );
    let views = c.call(
        "export_all_views",
        json!({ "folder": file("views"), "formats": ["svg"] }),
    );
    assert_eq!(views["written"].as_array().unwrap().len(), 8);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_ai_can_import_a_building_and_place_cameras_in_it() {
    let fixture = |name: &str| {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/bimcraft");
        let path = std::path::Path::new(folder).join(name);
        std::fs::canonicalize(path)
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned()
    };
    let mut c = Client::start();
    assert!(
        c.refusal(
            "import_model",
            json!({ "path": fixture("maison.glb"), "keep_views": true })
        )
        .contains("no imported model")
    );
    let house = c.call("import_model", json!({ "path": fixture("maison.glb") }));
    assert_eq!(house["storeys"], json!([0.0]));
    let survey = c.call("survey_model", json!({}));
    let rooms = survey["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 4);

    let v = c.call(
        "frame_room",
        json!({ "point": rooms[1]["point"], "view": "two_point", "eye_height": 2.0, "name": "Chambre" }),
    );
    assert_eq!(
        (&v["finite_vanishing_points"], &v["view"]),
        (&json!(2), &json!("view-2"))
    );
    assert_eq!(v["observer"]["eye_height"], 2.0);
    assert!(
        c.refusal("frame_room", json!({ "point": [100.0, 100.0] }))
            .contains("survey_model")
    );
    // Aimed 2° off the wall: brought square to it.
    let v = c.call(
        "place_camera",
        json!({ "eye": [1.0, 2.0], "target": [5.0, 2.14], "name": "Séjour" }),
    );
    assert_eq!(v["finite_vanishing_points"], 1);
    let v = c.call("orient_view", json!({ "to": "diagonal" }));
    assert_eq!(v["finite_vanishing_points"], 2);
    assert_eq!(
        (&v["observer"]["x"], &v["observer"]["y"]),
        (&json!(1.0), &json!(2.0))
    );

    c.call("rename_view", json!({ "id": "view-1", "name": "Face / nord" }));
    c.call("duplicate_view", json!({}));
    let left = c.call("remove_view", json!({ "id": "view-4" }));
    assert_eq!(left["views"].as_array().unwrap().len(), 3);
    assert!(
        c.refusal("open_view", json!({ "id": "view-9" }))
            .contains("view-9")
    );
    assert!(
        c.refusal("set_volume", json!({ "width": 3.0 }))
            .contains("imported")
    );

    let roofs = c.call("list_objects", json!({ "category": "roof" }));
    assert_eq!(roofs["matching"], 1);
    let hidden = c.call("set_visibility", json!({ "category": "roof", "visible": false }));
    assert_eq!(hidden["hidden"][0], roofs["objects"][0]["id"]);

    let folder = std::env::temp_dir().join(format!("perspectiva-mcp-house-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = |name: &str| folder.join(name).display().to_string();
    assert!(
        c.refusal("save_project", json!({ "path": file("m.perspectiva.json") }))
            .contains(".perspectiva file")
    );
    c.call("save_project", json!({ "path": file("m.perspectiva") }));
    c.call("new_project", json!({ "template": "cube" }));
    let back = c.call("open_project", json!({ "path": file("m.perspectiva") }));
    assert_eq!(
        (&back["views"], &back["imported_model"]),
        (&json!(3), &house["imported_model"])
    );
    let written = c.call(
        "export_all_views",
        json!({ "folder": file("vues"), "formats": ["pdf"], "which": "saved" }),
    );
    assert_eq!(written["written"].as_array().unwrap().len(), 3);
    assert!(folder.join("vues").join("view-1 Face - nord.pdf").exists());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn http_clients_share_a_session_and_web_pages_are_kept_out() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_perspectiva-mcp"))
        .args(["--http", "0"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let address = line
        .split("http://")
        .nth(1)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    let post = |body: Value, extra: &str| {
        let body = body.to_string();
        let mut s = TcpStream::connect(&address).unwrap();
        write!(
            s,
            "POST /mcp HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        s.read_to_string(&mut answer).unwrap();
        answer
    };
    let start = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": hello() });
    let open = || {
        let answer = post(start.clone(), "");
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        let id = answer
            .lines()
            .find(|l| l.to_lowercase().starts_with("mcp-session-id:"))
            .unwrap()
            .to_owned();
        post(
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            &format!("{id}\r\n"),
        );
        format!("{id}\r\n")
    };
    let call = |id: &str, tool: &str, arguments: Value| {
        let params = json!({ "name": tool, "arguments": arguments });
        post(
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params }),
            id,
        )
    };
    let (one, two) = (open(), open());
    assert!(
        call(
            &one,
            "new_project",
            json!({ "template": "cube", "name": "Partagé" })
        )
        .contains("Partagé")
    );
    assert!(
        call(&two, "get_project", json!({})).contains("Partagé"),
        "both see the same project"
    );
    let page = post(start.clone(), "Origin: https://example.com\r\n");
    assert!(page.starts_with("HTTP/1.1 403"), "{page}");
    child.kill().unwrap();
    child.wait().unwrap();
}

fn count(v: &Value) -> usize {
    v.as_array().unwrap().len()
}

#[test]
fn an_ai_can_light_measure_write_and_retouch() {
    let mut c = Client::start();
    c.call("new_project", json!({ "template": "furnished_room" }));
    let before = c.call("get_project", json!({}));

    let all = c.call(
        "set_construction",
        json!({ "level": "complete", "plan": true, "strength": 0.4, "palette": "graphite" }),
    );
    let layers = all["layers"].as_object().unwrap();
    assert_eq!(layers.len(), 42);
    assert!(layers.values().all(|l| l["shown"] == true));
    // Everything in one word, with its opacities; then the sheet without its sketch.
    let whole = c.call(
        "set_construction",
        json!({ "everything": true, "strength": 1.5, "group_strengths": { "drawing": 0.25 }, "side": 1.0 }),
    );
    assert_eq!(
        (&whole["everything"], &whole["side"], &whole["sketch"]),
        (&json!(true), &json!(1.0), &json!(true))
    );
    assert_eq!(whole["group_strengths"], json!({ "drawing": 0.25 }));
    let bare = c.call(
        "set_construction",
        json!({ "sketch": false, "side": 0, "strength": 1.0, "group_strengths": { "drawing": 1.0 } }),
    );
    assert_eq!(
        (
            &bare["everything"],
            &bare["side"],
            &bare["layers"]["sketch"]["shown"]
        ),
        (&json!(false), &json!(null), &json!(false))
    );
    assert!(
        c.refusal("set_construction", json!({ "group_strengths": { "plan": 5.0 } }))
            .contains("strength")
    );
    let fewer = c.call(
        "set_construction",
        json!({ "groups": { "vanishing": false }, "layers": { "slopes": true } }),
    );
    assert_eq!(fewer["layers"]["vanishing_lines"]["shown"], false);
    assert_eq!(fewer["layers"]["slopes"]["shown"], true);
    let one = c.call("set_construction", json!({ "only": "station" }));
    assert_eq!(
        (
            &one["layers"]["station"]["shown"],
            &one["layers"]["horizon"]["shown"]
        ),
        (&json!(true), &json!(false))
    );
    let faint = c.call("set_line_style", json!({ "layer": "station", "opacity": 0.2 }));
    assert!((faint["layers"]["station"]["style"]["opacity"].as_f64().unwrap() - 0.2).abs() < 1e-6);
    assert!(
        c.refusal("set_line_style", json!({ "layer": "station", "opacity": 3.0 }))
            .contains("opacity")
    );

    let light = c.call(
        "set_light",
        json!({ "source": { "sun": { "azimuth": 200.0, "elevation": 35.0 } }, "open": true }),
    );
    assert_eq!(light["light"]["source"]["sun"]["elevation"], 35.0);
    let lines = c.call("drawing_report", json!({}))["lines"].clone();
    assert!(lines["cast_shadow"].as_u64().unwrap() > 10 && lines["light_rays"].as_u64().unwrap() > 0);
    assert_eq!(c.call("set_light", json!({ "on": false }))["light"], json!(null));

    let corners = c.call("list_corners", json!({ "count": 2 }));
    assert_eq!(count(&corners["corners"]), 2);
    let ends = [&corners["corners"][0]["point"], &corners["corners"][1]["point"]];
    let added = c.call(
        "add_dimensions",
        json!({ "dimensions": [{ "from": ends[0], "to": ends[1] }] }),
    );
    assert_eq!(count(&added["dimensions"]), 1);
    c.call(
        "add_notes",
        json!({ "notes": [{ "text": "Parquet", "about": [2.0, 2.0, 0.0] }] }),
    );
    assert!(
        c.refusal("add_notes", json!({ "notes": [{ "text": "?" }] }))
            .contains("`at`")
    );
    c.call(
        "add_circles",
        json!({ "circles": [{ "center": [2.0, 1.5, 0.0], "normal": [0, 0, 1], "radius": 0.5 }] }),
    );
    c.call(
        "draw_stroke",
        json!({ "points": [[-5, 0], [5, 0]], "color": [200, 0, 0], "opacity": 0.5 }),
    );
    assert!(
        c.refusal(
            "draw_stroke",
            json!({ "points": [[-5, 0], [5, 0]], "widths": [0.2] })
        )
        .contains("widths")
    );
    c.call(
        "draw_stroke",
        json!({ "points": [[-5, 0], [5, 0]], "widths": [0.2, 0.8] }),
    );
    c.call("undo", json!({}));
    let list = c.call("erase", json!({ "points": [[0, -5], [0, 5]], "radius": 0.5 }));
    assert_eq!(
        (
            count(&list["notes"]),
            count(&list["circles"]),
            count(&list["retouches"])
        ),
        (1, 1, 2)
    );
    let one = c.call(
        "set_construction",
        json!({ "level": "simplified", "objects": ["table"] }),
    );
    assert_eq!(one["only_objects"], json!(["table"]));
    assert_eq!(one["layers"]["object_heights"]["shown"], json!(true));
    let none = c.call("set_construction", json!({ "objects": [] }));
    assert_eq!(none["only_objects"], Value::Null);
    assert!(
        c.refusal("set_construction", json!({ "objects": ["nothing"] }))
            .contains("nothing")
    );

    let cut = c.call(
        "cut_view",
        json!({ "along": [[0.0, 1.0], [5.0, 1.0]], "height": 2.0 }),
    );
    assert_eq!(count(&cut["cuts"]), 2);
    let moved = c.call("update_cut", json!({ "index": 0, "slide": 0.5, "turn": true }));
    assert_eq!(moved["cuts"][0]["through"][1], json!(1.5));
    assert_eq!(moved["cuts"][0]["kept"][1], json!(-1.0));
    c.call("update_cut", json!({ "index": 0, "remove": true }));
    assert_eq!(count(&c.call("cut_view", json!({}))["cuts"]), 1);
    assert!(
        c.refusal("update_cut", json!({ "index": 1 }))
            .contains("cut_view")
    );

    let left = c.call("remove_annotation", json!({ "kind": "retouches", "index": 1 }));
    assert_eq!(count(&left["retouches"]), 1);
    assert!(
        c.refusal("remove_annotation", json!({ "kind": "notes", "index": 7 }))
            .contains("7")
    );
    let none = c.call("clear_annotations", json!({}));
    assert!(
        ["circles", "dimensions", "notes", "retouches"]
            .iter()
            .all(|k| count(&none[k]) == 0)
    );
    while c.raw("undo", json!({}))["isError"] != true {}
    // Back to the room the server starts with, then forward to the one asked for.
    c.call("redo", json!({}));
    assert_eq!(c.call("get_project", json!({})), before);
}

#[test]
fn a_model_is_followed_while_its_author_works() {
    let folder = std::env::temp_dir().join(format!("perspectiva-mcp-follow-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("tour.obj");
    let tower = |height: f64| {
        let mut s = String::from("# units: meters\n# z up\nusemtl beton\no tour\n");
        for i in 0..8 {
            let on = |bit: u32| f64::from((i >> bit) & 1);
            s += &format!("v {} {} {}\n", on(0) * 3.0, on(1) * 4.0, on(2) * height);
        }
        s + "f 1 3 4 2\nf 5 6 8 7\nf 1 2 6 5\nf 3 7 8 4\nf 1 5 7 3\nf 2 4 8 6\n"
    };
    std::fs::write(&path, tower(9.0)).unwrap();
    let mut c = Client::start();
    assert!(
        c.refusal("follow_model", json!({ "refresh": true }))
            .contains("import_model")
    );
    c.call("import_model", json!({ "path": path.display().to_string() }));
    let top = |c: &mut Client| {
        c.call("list_objects", json!({}))["objects"][0]["bounds"][1][2]
            .as_f64()
            .unwrap()
    };
    assert_eq!(top(&mut c), 9.0);
    c.call("duplicate_view", json!({ "name": "Autre" }));

    std::fs::write(&path, tower(12.5)).unwrap();
    let mut waited = 0;
    while top(&mut c) != 12.5 {
        waited += 1;
        assert!(waited < 100, "the saved model is taken by itself");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(count(&c.call("list_views", json!({}))["views"]), 2);
    let link = c.call("follow_model", json!({ "follow": false }));
    assert_eq!(
        (&link["followed"], &link["times_renewed"], &link["problem"]),
        (&json!(false), &json!(1), &json!(null))
    );

    // Left alone, it is taken when asked.
    std::fs::write(&path, tower(7.0)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(top(&mut c), 12.5);
    c.call("follow_model", json!({ "refresh": true }));
    assert_eq!(top(&mut c), 7.0);
    c.call("adjust_model", json!({ "scale": 0.1 }));
    assert!((top(&mut c) - 0.7).abs() < 1e-12);
    let written = c.call(
        "export_all_views",
        json!({ "folder": folder.join("vues").display().to_string(), "formats": ["pdf", "png"], "which": "saved", "one_file": true }),
    );
    assert_eq!(count(&written["written"]), 2);
    assert!(folder.join("vues/views-pdf.pdf").exists() && folder.join("vues/views-png.zip").exists());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_buttons_of_other_programs_are_put_and_taken_away() {
    let folder = std::env::temp_dir().join(format!("perspectiva-mcp-buttons-{}", std::process::id()));
    let (plugins, models) = (folder.join("bimcraft/plugins"), folder.join("sketchcraft"));
    std::fs::create_dir_all(&plugins).unwrap();
    std::fs::create_dir_all(&models).unwrap();
    let mut c = Client::start_with(&[
        ("BIMCRAFT_FAVORITES", folder.join("bimcraft/favorites.json")),
        ("BIMCRAFT_PLUGINS", plugins.clone()),
        ("APPDATA", folder.clone()),
        ("XDG_DATA_HOME", folder.clone()),
        ("HOME", folder.clone()),
        ("SKETCHCRAFT_DOC", models.join("live.sketchcraft")),
    ]);
    let installed = |r: &Value| -> Vec<bool> {
        let all = r["programs"].as_array().unwrap();
        all.iter().map(|p| p["installed"].as_bool().unwrap()).collect()
    };
    assert_eq!(installed(&c.call("program_buttons", json!({}))), [false, false]);
    assert_eq!(count(&c.call("recent_models", json!({}))["open_now"]), 0);
    let r = c.call(
        "program_buttons",
        json!({ "action": "install", "program": "bimcraft" }),
    );
    assert_eq!(installed(&r), [true]);
    assert!(plugins.join("perspectiva/perspectiva.wasm").is_file());
    assert!(!models.join("Plugins").exists());
    c.call("program_buttons", json!({ "action": "install" }));
    assert!(models.join("Plugins/perspectiva/main.js").is_file());
    assert_eq!(installed(&c.call("program_buttons", json!({}))), [true, true]);
    let r = c.call("program_buttons", json!({ "action": "remove" }));
    assert_eq!(installed(&r), [false, false]);
    assert!(!plugins.join("perspectiva").exists() && !models.join("Plugins/perspectiva").exists());

    // Nothing is open there: said, and the project is left as it was.
    let before = c.call("get_project", json!({}));
    for tool in ["send_to_sheet", "send_camera"] {
        assert!(!c.refusal(tool, json!({})).is_empty());
    }
    for program in ["bimcraft", "sketchcraft"] {
        assert!(c.refusal("open_live", json!({ "program": program })).len() > 20);
    }
    assert_eq!(c.call("get_project", json!({})), before);

    // The drawings of a model can be kept up to date where they can be put, and it is remembered.
    let keep = json!({ "keep_sheets": true });
    assert!(c.refusal("follow_model", keep.clone()).contains("BIMCraft"));
    let slab = r#"{ "format": 1, "vertices": { "1": {"p": [0,0,0]}, "2": {"p": [4,0,0]}, "3": {"p": [4,3,0]} },
        "faces": { "10": {"outer": [1,2,3], "group": 20} }, "groups": { "20": {"name": "Dalle", "parent": null} } }"#;
    std::fs::write(models.join("live.sketchcraft"), slab).unwrap();
    let open = json!({ "program": "sketchcraft" });
    c.call("open_live", open.clone());
    let kept = |c: &mut Client, p: Value| c.call("follow_model", p)["sheets_kept_up_to_date"].clone();
    assert_eq!(kept(&mut c, json!({})), false);
    assert_eq!(kept(&mut c, keep), true);
    c.call("open_live", open.clone());
    assert_eq!(kept(&mut c, json!({})), true);
    assert_eq!(kept(&mut c, json!({ "keep_sheets": false })), false);
    c.call("open_live", open);
    assert_eq!(kept(&mut c, json!({})), false);
    std::fs::remove_dir_all(&folder).unwrap();
}
