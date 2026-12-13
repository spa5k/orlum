// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Loopback helpers shared by the network tests.

use std::net::{SocketAddr, TcpListener, TcpStream};

/// A 127.0.0.1 TCP port that refuses connections for as long as this value lives.
///
/// A listener that is bound and dropped frees its port for any test running in parallel,
/// which may then listen on it. This port is the client end of a live loopback connection
/// instead: nothing listens on it, and the OS gives it to no other socket meanwhile.
pub(crate) struct ClosedPort {
    addr: SocketAddr,
    _conn: (TcpStream, TcpStream),
}

impl ClosedPort {
    pub(crate) fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let client = TcpStream::connect(listener.local_addr().expect("addr")).expect("connect");
        let (server, _) = listener.accept().expect("accept");
        let addr = client.local_addr().expect("addr");
        Self {
            addr,
            _conn: (client, server),
        }
    }

    pub(crate) fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub(crate) fn port(&self) -> u16 {
        self.addr.port()
    }
}
