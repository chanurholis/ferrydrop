//! Accepts connections from browsers, but not too many.

use std::{
    collections::HashMap,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use axum::{
    extract::connect_info::Connected,
    serve::{IncomingStream, Listener},
};
use parking_lot::Mutex;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
};

/// Every connection needs a file, and the system only allows a limited number of them.
const MAX_CONNECTIONS: usize = 128;

/// Browsers open about six connections at once.
const MAX_CONNECTIONS_PER_ADDRESS: usize = 16;

/// How many connections each address has.
type Counts = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// Closes connections above the limits right away, so that one device cannot take them all.
pub(crate) struct LimitedListener {
    listener: TcpListener,
    counts: Counts,
}

impl LimitedListener {
    pub(crate) fn new(listener: TcpListener) -> Self {
        Self {
            listener,
            counts: Counts::default(),
        }
    }
}

impl Listener for LimitedListener {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            // This also waits a moment after an error.
            let (stream, address) = Listener::accept(&mut self.listener).await;
            if let Some(place) = Place::take(&self.counts, address.ip()) {
                let connection = Connection {
                    stream,
                    _place: place,
                };
                return (connection, address);
            }
            tracing::debug!("{address} has too many connections");
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

/// One of the allowed connections. It is free again when this is dropped.
struct Place {
    counts: Counts,
    address: IpAddr,
}

impl Place {
    fn take(counts: &Counts, address: IpAddr) -> Option<Self> {
        let mut open = counts.lock();
        let own = open.get(&address).copied().unwrap_or_default();
        if own >= MAX_CONNECTIONS_PER_ADDRESS || open.values().sum::<usize>() >= MAX_CONNECTIONS {
            return None;
        }
        open.insert(address, own + 1);
        Some(Self {
            counts: Arc::clone(counts),
            address,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut open = self.counts.lock();
        if let Some(count) = open.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.address);
            }
        }
    }
}

/// A connection that counts for the limits as long as it is open.
pub(crate) struct Connection {
    stream: TcpStream,
    _place: Place,
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, data)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        data: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write_vectored(context, data)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

/// The address of the browser.
#[derive(Clone, Copy)]
pub(crate) struct BrowserAddress(pub IpAddr);

impl Connected<IncomingStream<'_, LimitedListener>> for BrowserAddress {
    fn connect_info(stream: IncomingStream<'_, LimitedListener>) -> Self {
        Self(stream.remote_addr().ip())
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    #[test]
    fn one_address_cannot_take_all_connections() {
        let counts = Counts::default();
        let address = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
        let other = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 21));

        let mut places: Vec<_> = (0..MAX_CONNECTIONS_PER_ADDRESS)
            .filter_map(|_| Place::take(&counts, address))
            .collect();
        assert_eq!(places.len(), MAX_CONNECTIONS_PER_ADDRESS);
        assert!(Place::take(&counts, address).is_none());
        assert!(Place::take(&counts, other).is_some());

        places.pop();
        assert!(Place::take(&counts, address).is_some());
        drop(places);
        assert!(counts.lock().is_empty());
    }

    #[test]
    fn all_addresses_together_have_a_limit() {
        let counts = Counts::default();
        let address = |number: usize| IpAddr::V4(Ipv4Addr::from_bits(number as u32));

        let places: Vec<_> = (0..1000)
            .filter_map(|number| Place::take(&counts, address(number)))
            .collect();

        assert_eq!(places.len(), MAX_CONNECTIONS);
    }
}
