//! Screenshots without the shell: `cargo run -p smooth-platform --example shot -- part [folder]`.
//! Takes one picture, of everything or of a chosen part, and saves it. `keys` waits for the keys instead.
use smooth_platform::capture::{self, Event, Options};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let what = args.first().map_or("part", |s| s.as_str());
    let dir = PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let o = Options { pointer: true, magnify: true, hide: true, accent: 0xd0675b, help: "Drag to choose an area. Enter keeps it, Esc gives up.".into() };
    capture::start(o, Arc::new(move |e| drop(tx.lock().unwrap().send(e))));
    if what != "keys" {
        capture::take(what == "part");
    }
    let mut n = 0;
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(60)) {
        match e {
            Event::Busy(b) => println!("another program has a key: {b}"),
            Event::Failed => println!("no picture"),
            Event::Taken(p) => {
                n += 1;
                smooth_platform::util::thread("save", {
                    let to = dir.join(format!("shot.{n}.png"));
                    move || println!("{p:?} {to:?} {:?}", smooth_platform::image::save_png(&to, &p))
                });
                if what != "keys" {
                    std::thread::sleep(Duration::from_secs(2));
                    break;
                }
            }
        }
    }
    capture::stop();
}
