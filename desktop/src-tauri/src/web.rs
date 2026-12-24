//! What the integrated browser may show: servers of this computer, and how the project starts its own.
use crate::{App, checks, store::Response};
use serde::Serialize;
use std::{
    net::{Ipv4Addr, SocketAddr, TcpStream},
    thread,
    time::Duration,
};

/// Added to every frame. It leaves at once anywhere but in the page being shown.
pub const PICKER: &str = include_str!("picker.js");

/// The usual ports of development servers. Nothing else is tried.
const PORTS: [u16; 14] = [3000, 3001, 4200, 4321, 5000, 5173, 5174, 5175, 6006, 8000, 8080, 8081, 8787, 8888];

#[derive(Serialize)]
pub struct Targets {
    /// Commands of the project that start a server.
    pub starts: Vec<Start>,
    /// Something answers there. It may belong to another project.
    pub ports: Vec<u16>,
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Start {
    pub folder: String,
    pub command: String,
}

fn listening() -> Vec<u16> {
    let tries = PORTS.map(|port| {
        thread::spawn(move || {
            let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let v6 = SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port));
            [at, v6]
                .iter()
                .any(|a| TcpStream::connect_timeout(a, Duration::from_millis(250)).is_ok())
                .then_some(port)
        })
    });
    tries.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
}

#[tauri::command(async)]
pub fn web_targets(app: tauri::State<'_, App>, epoch: u32) -> Response<Targets> {
    let root = app.at(epoch)?.1;
    Ok(Targets { starts: checks::servers(&root), ports: listening() })
}
