//! Space Tether panel applet: default-agent switcher, quota bars and quick launcher.

mod applet;
mod watch;

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<applet::Applet>(())
}
