use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::runtime::Runtime;
use trust_dns_server::server::{ServerFuture};

mod handler;
use handler::GeoDnsHandler;

fn main() {
    let rt = Runtime::new().expect("Failed to create Tokio runtime");

    rt.block_on(async {
        let db_path = format!("{}/GeoLite2-City.mmdb", env!("OUT_DIR"));
        let reader = maxminddb::Reader::open_readfile(&db_path).unwrap();
        let handler = GeoDnsHandler {
            reader: Arc::new(reader),
        };
        let mut server = ServerFuture::new(handler);

        let socket_addr: SocketAddr = "127.0.0.1:5354".parse().unwrap();
        let udp_socket = UdpSocket::bind(socket_addr).await.unwrap();

        server.register_socket(udp_socket);

        println!("DNS server listening on 127.0.0.1:5354");

        if let Err(e) = server.block_until_done().await {
            eprintln!("Server failed: {}", e);
        }
    });
}
