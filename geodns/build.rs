use std::env;
use std::fs::File;
use std::path::Path;
use std::io::{copy, Read};
use flate2::read::GzDecoder;

fn main() {
    let out_dir = env::var("OUT_DIR").unwrap();
    let dest_path = Path::new(&out_dir).join("GeoLite2-City.mmdb");

    if !dest_path.exists() {
        let url = "https://github.com/wp-statistics/GeoLite2-City/raw/master/GeoLite2-City.mmdb.gz";
        let response = reqwest::blocking::get(url).expect("Failed to download GeoLite2-City database");
        let content = response.bytes().expect("Failed to read response bytes");
        println!("Downloaded {} bytes", content.len());
        let mut dest = File::create(&dest_path).expect("Failed to create destination file");
        let mut gz_decoder = GzDecoder::new(&content[..]);
        copy(&mut gz_decoder, &mut dest).expect("Failed to decompress database");
    }

    println!("cargo:rerun-if-changed=build.rs");
}
