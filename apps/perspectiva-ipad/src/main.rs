//! PERSPECTIVA on an iPad: the same interface and engine as on a computer, on its own processor and
//! graphics, with the files of the Files app. See `docs/IPAD.md`.

#[cfg(target_os = "ios")]
mod desk;

#[cfg(target_os = "ios")]
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::WindowId,
};

/// Reads a BIMCraft, IFC or Revit file away from the interface. The engine goes down deep models by
/// recursion, further than a thread usually has room for.
#[cfg(all(target_os = "ios", feature = "engine"))]
fn read(file: Vec<u8>) -> Result<Vec<u8>, String> {
    const ROOM: usize = 64 << 20;
    let work = std::thread::Builder::new()
        .stack_size(ROOM)
        .spawn(move || perspectiva_bimc::convert(file))
        .map_err(|e| e.to_string())?;
    work.join()
        .unwrap_or_else(|_| Err("la lecture s'est arrêtée avant la fin".into()))
}

/// Asks the graphics of this iPad for what they can do, and no more: egui asks for what a computer can,
/// which old iPads and simulated ones refuse.
#[cfg(target_os = "ios")]
fn graphics() -> eframe::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.device_descriptor = std::sync::Arc::new(|adapter| eframe::wgpu::DeviceDescriptor {
        label: Some("PERSPECTIVA"),
        required_limits: adapter.limits(),
        ..Default::default()
    });
    eframe::WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

/// Gives the application what the iPad sends, with the keys of its keyboard on the screen named as those
/// of a computer: « Entrée » comes as the character of a new line, which egui drops.
#[cfg(target_os = "ios")]
struct Keys<'a>(eframe::EframeWinitApplication<'a>);

#[cfg(target_os = "ios")]
impl ApplicationHandler<eframe::UserEvent> for Keys<'_> {
    fn window_event(&mut self, l: &ActiveEventLoop, id: WindowId, mut event: WindowEvent) {
        if let WindowEvent::KeyboardInput { event: key, .. } = &mut event {
            let name = match &key.logical_key {
                Key::Character(c) if matches!(c.as_str(), "\n" | "\r") => Some(NamedKey::Enter),
                Key::Character(c) if c == "\t" => Some(NamedKey::Tab),
                _ => None,
            };
            if let Some(name) = name {
                key.logical_key = Key::Named(name);
            }
        }
        self.0.window_event(l, id, event);
    }

    fn resumed(&mut self, l: &ActiveEventLoop) {
        self.0.resumed(l);
    }

    fn new_events(&mut self, l: &ActiveEventLoop, cause: StartCause) {
        self.0.new_events(l, cause);
    }

    fn user_event(&mut self, l: &ActiveEventLoop, event: eframe::UserEvent) {
        self.0.user_event(l, event);
    }

    fn device_event(&mut self, l: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.0.device_event(l, id, event);
    }

    fn about_to_wait(&mut self, l: &ActiveEventLoop) {
        self.0.about_to_wait(l);
    }

    fn suspended(&mut self, l: &ActiveEventLoop) {
        self.0.suspended(l);
    }

    fn exiting(&mut self, l: &ActiveEventLoop) {
        self.0.exiting(l);
    }

    fn memory_warning(&mut self, l: &ActiveEventLoop) {
        self.0.memory_warning(l);
    }
}

#[cfg(target_os = "ios")]
fn main() -> eframe::Result {
    use perspectiva_project::{Document, Template, folder, share};

    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .init();
    #[cfg(feature = "engine")]
    perspectiva_platform::set_reader(read);
    let session = share(Document::new(Template::FurnishedRoom));
    let options = eframe::NativeOptions {
        // egui has no place of its own for this on an iPad.
        persistence_path: folder().map(|f| f.join("interface.ron")),
        // The iPad decides of the size of the window.
        persist_window: false,
        wgpu_options: graphics(),
        ..Default::default()
    };
    let events = EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    let app = eframe::create_native(
        "perspectiva",
        options,
        Box::new(|cc| {
            cc.egui_ctx.add_plugin(desk::Hears);
            Ok(Box::new(perspectiva_ui::App::new(cc, session)))
        }),
        &events,
    );
    events.run_app(&mut Keys(app))?;
    Ok(())
}

#[cfg(not(target_os = "ios"))]
fn main() {
    eprintln!("this program is for iPad: see docs/IPAD.md");
}
