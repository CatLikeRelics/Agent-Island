use aes::{
    cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit},
    Aes128,
};
use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::{net::SocketAddrV4, time::Duration};
use subtle::ConstantTimeEq;
use tokio::{net::UdpSocket, time::timeout};
use zeroize::Zeroizing;

pub(super) const PORT: u16 = 54321;
const HEADER_SIZE: usize = 32;
const MAGIC: [u8; 2] = [0x21, 0x31];
const HELLO: [u8; HEADER_SIZE] = [
    0x21, 0x31, 0x00, 0x20, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
];

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Timeout,
    Unavailable,
    InvalidResponse,
    InvalidToken,
    Device(Option<i64>),
}

pub(super) struct Client {
    socket: UdpSocket,
    token: Zeroizing<[u8; 16]>,
    device_id: u32,
    stamp: u32,
    id: u16,
    buffer: Box<[u8]>,
}

impl Client {
    pub(super) async fn connect(
        address: SocketAddrV4,
        token: &str,
        handshake_timeout: Duration,
    ) -> Result<Self, Error> {
        let token = decode_token(token)?;
        let mut seed = [0; 2];
        getrandom::fill(&mut seed).map_err(|_| Error::Unavailable)?;
        let socket = UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|_| Error::Unavailable)?;
        socket
            .connect(address)
            .await
            .map_err(|_| Error::Unavailable)?;
        let mut buffer = vec![0; usize::from(u16::MAX)].into_boxed_slice();

        let header = timeout(handshake_timeout, async {
            socket.send(&HELLO).await.map_err(|_| Error::Unavailable)?;
            let size = socket
                .recv(&mut buffer)
                .await
                .map_err(|_| Error::Unavailable)?;
            if size != HEADER_SIZE {
                return Err(Error::InvalidResponse);
            }
            parse_header(&buffer[..size])
        })
        .await
        .map_err(|_| Error::Timeout)??;

        Ok(Self {
            socket,
            token,
            device_id: header.device_id,
            stamp: header.stamp,
            id: u16::from_be_bytes(seed) % 9998,
            buffer,
        })
    }

    pub(super) async fn properties(
        &mut self,
        params: &[Value],
        deadline: Duration,
    ) -> Result<Value, Error> {
        self.id = self.id % 9998 + 1;
        let request = json!({"id": self.id, "method": "get_properties", "params": params});
        let packet = encode(
            &request,
            self.device_id,
            self.stamp.wrapping_add(1),
            &self.token,
        )?;

        timeout(deadline, async {
            self.socket
                .send(&packet)
                .await
                .map_err(|_| Error::Unavailable)?;
            loop {
                let size = self
                    .socket
                    .recv(&mut self.buffer)
                    .await
                    .map_err(|_| Error::Unavailable)?;
                let packet = &mut self.buffer[..size];
                let header = parse_header(packet)?;
                if size == HEADER_SIZE || header.device_id != self.device_id {
                    continue;
                }
                let response = decode(packet, &self.token)?;
                if response["id"].as_u64() != Some(u64::from(self.id)) {
                    continue;
                }
                self.stamp = header.stamp;
                if let Some(error) = response.get("error") {
                    return Err(Error::Device(error["code"].as_i64()));
                }
                return response
                    .get("result")
                    .cloned()
                    .ok_or(Error::InvalidResponse);
            }
        })
        .await
        .map_err(|_| Error::Timeout)?
    }
}

struct Header {
    device_id: u32,
    stamp: u32,
}

fn parse_header(packet: &[u8]) -> Result<Header, Error> {
    if packet.len() < HEADER_SIZE
        || packet[..2] != MAGIC
        || usize::from(u16::from_be_bytes([packet[2], packet[3]])) != packet.len()
    {
        return Err(Error::InvalidResponse);
    }
    Ok(Header {
        device_id: u32::from_be_bytes(packet[8..12].try_into().unwrap()),
        stamp: u32::from_be_bytes(packet[12..16].try_into().unwrap()),
    })
}

fn decode_token(token: &str) -> Result<Zeroizing<[u8; 16]>, Error> {
    let mut bytes = Zeroizing::new([0; 16]);
    if token.len() != bytes.len() * 2 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::InvalidToken);
    }
    for (byte, pair) in bytes.iter_mut().zip(token.as_bytes().chunks_exact(2)) {
        let digits = std::str::from_utf8(pair).map_err(|_| Error::InvalidToken)?;
        *byte = u8::from_str_radix(digits, 16).map_err(|_| Error::InvalidToken)?;
    }
    Ok(bytes)
}

// The framing, digest and cipher are fixed by the miIO LAN protocol.
fn checksum(packet: &[u8], token: &[u8; 16]) -> [u8; 16] {
    Md5::new()
        .chain_update(&packet[..16])
        .chain_update(token)
        .chain_update(&packet[HEADER_SIZE..])
        .finalize()
        .into()
}

fn cipher_material(token: &[u8; 16]) -> (Zeroizing<[u8; 16]>, Zeroizing<[u8; 16]>) {
    let key: Zeroizing<[u8; 16]> = Zeroizing::new(Md5::digest(token).into());
    let iv = Zeroizing::new(
        Md5::new()
            .chain_update(&*key)
            .chain_update(token)
            .finalize()
            .into(),
    );
    (key, iv)
}

fn encode(payload: &Value, device_id: u32, stamp: u32, token: &[u8; 16]) -> Result<Vec<u8>, Error> {
    let mut plaintext = serde_json::to_vec(payload).map_err(|_| Error::InvalidResponse)?;
    plaintext.push(0);
    let (key, iv) = cipher_material(token);
    let ciphertext = cbc::Encryptor::<Aes128>::new((&*key).into(), (&*iv).into())
        .encrypt_padded_vec_mut::<Pkcs7>(&plaintext);
    let size = u16::try_from(HEADER_SIZE + ciphertext.len()).map_err(|_| Error::InvalidResponse)?;
    let mut packet = vec![0; HEADER_SIZE];
    packet[..2].copy_from_slice(&MAGIC);
    packet[2..4].copy_from_slice(&size.to_be_bytes());
    packet[8..12].copy_from_slice(&device_id.to_be_bytes());
    packet[12..16].copy_from_slice(&stamp.to_be_bytes());
    packet.extend(ciphertext);
    let digest = checksum(&packet, token);
    packet[16..HEADER_SIZE].copy_from_slice(&digest);
    Ok(packet)
}

fn decode(packet: &mut [u8], token: &[u8; 16]) -> Result<Value, Error> {
    if !bool::from(checksum(packet, token).ct_eq(&packet[16..HEADER_SIZE])) {
        return Err(Error::InvalidToken);
    }
    let (key, iv) = cipher_material(token);
    let plaintext = cbc::Decryptor::<Aes128>::new((&*key).into(), (&*iv).into())
        .decrypt_padded_mut::<Pkcs7>(&mut packet[HEADER_SIZE..])
        .map_err(|_| Error::InvalidResponse)?;
    let end = plaintext
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |index| index + 1);
    serde_json::from_slice(&plaintext[..end]).map_err(|_| Error::InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    const TOKEN: &str = "000102030405060708090a0b0c0d0e0f";
    const DEVICE: u32 = 0x12345678;

    fn packet_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn exchanges_the_same_packets_as_the_previous_python_backend() {
        // Captured from python-miio's wire codec with a synthetic token.
        let request = packet_bytes(concat!(
            "213100a0000000001234567800000065e391f6b29b29335693d4160093b995d5",
            "5c1ea83475ceee90624fd7071b29dddd17fdeeebd0ef6372eb79e6057dcdd8140",
            "95e5c1f576241b7599cc27fd124fa49ac18f4dae7503d6763cf16d9b0a148360",
            "9ac8e043bf2af87c9e3ef803d3531d5d6baabb080ef8250b359832bef8c7855b",
            "c0177cca2517e04dd3a72c20b5df0e539f8839945d75273659ab6d5140c0991",
        ));
        let mut reply = packet_bytes(concat!(
            "21310090000000001234567800000066fc6b1b31e52677c65eb3264b6ccf7e07",
            "8add6dca8013f11ffc119f56a97c539a116fb841c18f031fee1e5cd49a025198",
            "06e222afd8bbc00660d17e41d5cd1150ec8176ad9d8fa4b7fd7b5071c1dade",
            "eac770f84ffd53f723a07791cd1d30a92dc8077330825cb947d4fe9211e9f8b",
            "c7e6ec16680507c335a7c84a12ea962c591",
        ));
        let token = decode_token(TOKEN).unwrap();
        assert_eq!(
            encode(
                &json!({
                    "id": 123, "method": "get_properties", "params": [
                        {"did": "real_power", "siid": 11, "piid": 2},
                        {"did": "on", "siid": 2, "piid": 1},
                    ],
                }),
                DEVICE,
                101,
                &token
            )
            .unwrap(),
            request
        );
        let header = parse_header(&reply).unwrap();
        assert_eq!((header.device_id, header.stamp), (DEVICE, 102));
        assert_eq!(decode(&mut reply, &[0; 16]), Err(Error::InvalidToken));
        assert_eq!(
            decode(&mut reply, &token).unwrap(),
            json!({
                "id": 123, "result": [
                    {"did": "real_power", "code": 0, "value": 0},
                    {"did": "on", "code": 0, "value": false},
                ],
            })
        );
    }

    #[test]
    fn reads_properties_over_udp_and_times_out_if_the_device_stops_replying() {
        tauri::async_runtime::block_on(async {
            let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let SocketAddr::V4(address) = server.local_addr().unwrap() else {
                panic!("expected IPv4")
            };
            let properties = [json!({"did": "real_power", "siid": 11, "piid": 2})];
            let server_properties = properties.clone();
            let simulated_plug = tokio::spawn(async move {
                let mut packet = [0; 1024];
                let (size, peer) = server.recv_from(&mut packet).await.unwrap();
                assert_eq!(&packet[..size], &HELLO);
                let mut hello = HELLO;
                hello[8..12].copy_from_slice(&DEVICE.to_be_bytes());
                hello[12..16].copy_from_slice(&100_u32.to_be_bytes());
                server.send_to(&hello, peer).await.unwrap();

                let (size, peer) = server.recv_from(&mut packet).await.unwrap();
                let request = &mut packet[..size];
                let header = parse_header(request).unwrap();
                assert_eq!((header.device_id, header.stamp), (DEVICE, 101));
                let token = decode_token(TOKEN).unwrap();
                let request = decode(request, &token).unwrap();
                assert_eq!(request["method"], "get_properties");
                assert_eq!(request["params"], json!(server_properties));
                let reply = encode(
                    &json!({
                        "id": request["id"],
                        "result": [{"did": "real_power", "code": 0, "value": 0}],
                    }),
                    DEVICE,
                    102,
                    &token,
                )
                .unwrap();
                server.send_to(&reply, peer).await.unwrap();
                server
            });
            let deadline = Duration::from_secs(1);
            let mut client = Client::connect(address, TOKEN, deadline).await.unwrap();
            let response = client.properties(&properties, deadline).await.unwrap();
            assert_eq!(super::super::decode_power(&response).unwrap(), 0.0);
            let _silent_plug = timeout(deadline, simulated_plug).await.unwrap().unwrap();
            assert_eq!(
                client.properties(&properties, Duration::from_millis(30)).await,
                Err(Error::Timeout)
            );
        });
    }
}
