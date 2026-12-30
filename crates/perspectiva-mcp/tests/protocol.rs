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
        let mut child = Command::new(env!("CARGO_BIN_EXE_perspectiva-mcp"))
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
    assert!(tools.len() >= 40, "{}", tools.len());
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
