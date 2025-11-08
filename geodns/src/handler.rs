use async_trait::async_trait;
use std::net::Ipv4Addr;
use std::sync::Arc;
use trust_dns_server::authority::{MessageResponseBuilder};
use trust_dns_server::proto::rr::{RData, Record, RecordType};
use trust_dns_server::server::{Request, RequestHandler, ResponseHandler, ResponseInfo};
use trust_dns_server::proto::rr::rdata::A;
use trust_dns_server::proto::op::{Header, ResponseCode};
use maxminddb::geoip2;

#[derive(Clone)]
pub struct GeoDnsHandler {
    pub reader: Arc<maxminddb::Reader<Vec<u8>>>,
}

#[async_trait]
impl RequestHandler for GeoDnsHandler {
    async fn handle_request<R: ResponseHandler>(
        &self,
        request: &Request,
        mut _response_handle: R,
    ) -> ResponseInfo {
        let client_ip = request.src().ip();
        let city: Option<geoip2::City> = self.reader.lookup(client_ip).ok().and_then(|c| c);

        if let Some(city) = city {
            println!("Request from: {:?}, {:?}, {:?}", 
                city.city.as_ref().and_then(|c| c.names.as_ref()).and_then(|n| n.get("en")),
                city.subdivisions.as_ref().and_then(|s| s.get(0)).and_then(|s| s.names.as_ref()).and_then(|n| n.get("en")),
                city.country.as_ref().and_then(|c| c.names.as_ref()).and_then(|n| n.get("en"))
            );
        }

        let builder = MessageResponseBuilder::from_message_request(request);
        let mut header = Header::response_from_request(request.header());
        header.set_authoritative(true);

        let result = if request.query().query_type() == RecordType::A && request.query().name().to_string().to_lowercase() == "example.com." {
            let record = Record::from_rdata(request.query().name().into(), 60, RData::A(A::from(Ipv4Addr::new(127, 0, 0, 1))));
            header.set_response_code(ResponseCode::NoError);
            let response = builder.build(header, std::iter::once(&record), std::iter::empty(), std::iter::empty(), std::iter::empty());
            _response_handle.send_response(response).await
        } else {
            header.set_response_code(ResponseCode::NXDomain);
            let response = builder.build(header, std::iter::empty(), std::iter::empty(), std::iter::empty(), std::iter::empty());
            _response_handle.send_response(response).await
        };
        result.unwrap()
    }
}
