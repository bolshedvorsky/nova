//! A TLS 1.3 client (RFC 8446), the part `wget https://` needs: one cipher suite (TLS_AES_128_GCM_SHA256), one key
//! exchange (X25519), no session resumption, no client certificates. It checks the server's Finished message, so the
//! peer holds the key exchange's secret; WHO the peer is (its certificate chain and signature) is left to the caller:
//! `connect` hands the certificates and the CertificateVerify data to a `verify` function and goes on only when that
//! says yes. Generic over the byte stream underneath, so it is tested on the host against a real TLS server.
use crate::crypto::*;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

/// The byte stream under TLS (a TCP connection).
pub trait Transport {
    fn send(&mut self, data: &[u8]) -> Result<(), TlsError>;
    /// Bytes into `buf` (at least one), 0 when the other side has closed.
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, TlsError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TlsError {
    /// The stream under TLS failed (or ended in the middle of a record).
    Transport,
    /// The peer sent something that is no valid TLS 1.3.
    Protocol(&'static str),
    /// The peer needs something this client does not do.
    Unsupported(&'static str),
    /// An alert from the peer (its description code, RFC 8446 6).
    Alert(u8),
    /// A record or the Finished message did not authenticate.
    BadMac,
    /// The certificate was refused by the caller's check.
    Certificate(&'static str),
}

/// What the server proved, for the caller's check.
pub struct ServerProof<'a> {
    /// The certificates, the server's first, each in DER.
    pub certs: &'a [Vec<u8>],
    /// The signature scheme (0x0403 ecdsa_secp256r1_sha256, 0x0804 rsa_pss_rsae_sha256...) and the signature.
    pub scheme: u16,
    pub signature: &'a [u8],
    /// What the signature covers (RFC 8446 4.4.3): the context string and the transcript up to the Certificate.
    pub signed: &'a [u8],
    pub host: &'a str,
}

struct Keys { aead: AesGcm, iv: [u8; 12], secret: [u8; 32], seq: u64 }

impl Keys {
    fn new(secret: &[u8]) -> Keys {
        let key: [u8; 16] = expand_label(secret, "key", &[], 16).try_into().unwrap();
        let iv: [u8; 12] = expand_label(secret, "iv", &[], 12).try_into().unwrap();
        Keys { aead: AesGcm::new(&key), iv, secret: secret.try_into().unwrap(), seq: 0 }
    }
    fn nonce(&self) -> [u8; 12] {
        let mut n = self.iv;
        for (i, b) in self.seq.to_be_bytes().iter().enumerate() { n[4 + i] ^= b; }
        n
    }
}

const MAX_PLAIN: usize = 16384;

pub struct Tls<T: Transport> {
    t: T,
    raw: Vec<u8>,
    app: VecDeque<u8>,
    send: Keys,
    recv: Keys,
    closed: bool,
}

fn u16_at(b: &[u8], i: usize) -> Option<usize> { Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize) }
fn u24_at(b: &[u8], i: usize) -> Option<usize> { Some(((*b.get(i)? as usize) << 16) | ((*b.get(i + 1)? as usize) << 8) | *b.get(i + 2)? as usize) }

fn client_hello(random: &[u8; 32], session: &[u8; 32], public: &[u8; 32], host: &str) -> Vec<u8> {
    let mut ext = Vec::new();
    // server_name
    if !host.is_empty() {
        let n = host.len();
        ext.extend_from_slice(&[0, 0]); ext.extend_from_slice(&((n + 5) as u16).to_be_bytes());
        ext.extend_from_slice(&((n + 3) as u16).to_be_bytes()); ext.push(0); ext.extend_from_slice(&(n as u16).to_be_bytes()); ext.extend_from_slice(host.as_bytes());
    }
    ext.extend_from_slice(&[0, 10, 0, 4, 0, 2, 0, 0x1d]);                                // supported_groups: x25519
    // signature_algorithms: ecdsa_secp256r1_sha256, ecdsa_secp384r1_sha384, rsa_pss_rsae_sha256/384/512, rsa_pkcs1_sha256 (certificates)
    ext.extend_from_slice(&[0, 13, 0, 14, 0, 12, 4, 3, 5, 3, 8, 4, 8, 5, 8, 6, 4, 1]);
    ext.extend_from_slice(&[0, 43, 0, 3, 2, 3, 4]);                                      // supported_versions: TLS 1.3
    ext.extend_from_slice(&[0, 51, 0, 38, 0, 36, 0, 0x1d, 0, 32]); ext.extend_from_slice(public);   // key_share
    let mut body = Vec::new();
    body.extend_from_slice(&[3, 3]); body.extend_from_slice(random);
    body.push(32); body.extend_from_slice(session);
    body.extend_from_slice(&[0, 2, 0x13, 0x01]);                                         // TLS_AES_128_GCM_SHA256
    body.extend_from_slice(&[1, 0]);                                                     // no compression
    body.extend_from_slice(&(ext.len() as u16).to_be_bytes()); body.extend_from_slice(&ext);
    let mut m = alloc::vec![1u8, (body.len() >> 16) as u8, (body.len() >> 8) as u8, body.len() as u8];
    m.extend_from_slice(&body);
    m
}

impl<T: Transport> Tls<T> {
    /// Run the handshake. `random` fills a buffer with random bytes (it is the key exchange's only secret: use the
    /// system's entropy). `verify` is called with the server's certificates and signature once they have arrived.
    pub fn connect(t: T, host: &str, random: &mut dyn FnMut(&mut [u8]),
                   verify: &mut dyn FnMut(&ServerProof) -> Result<(), &'static str>) -> Result<Tls<T>, TlsError> {
        let (mut crandom, mut session, mut private) = ([0u8; 32], [0u8; 32], [0u8; 32]);
        random(&mut crandom); random(&mut session); random(&mut private);
        let public = x25519_public(&private);
        let hello = client_hello(&crandom, &session, &public, host);
        let mut transcript = Sha256::new();
        transcript.update(&hello);
        let mut tls = Tls { t, raw: Vec::new(), app: VecDeque::new(), send: Keys::new(&[0; 32]), recv: Keys::new(&[0; 32]), closed: false };
        let mut rec = alloc::vec![22u8, 3, 1];
        rec.extend_from_slice(&(hello.len() as u16).to_be_bytes()); rec.extend_from_slice(&hello);
        tls.t.send(&rec)?;

        // ServerHello (in the clear)
        let mut hs = Vec::new();
        let sh = loop {
            let (ty, body) = tls.read_record()?;
            match ty {
                20 => continue,
                21 => return Err(TlsError::Alert(*body.get(1).unwrap_or(&0))),
                22 => hs.extend_from_slice(&body),
                _ => return Err(TlsError::Protocol("unexpected record before the ServerHello")),
            }
            if hs.len() >= 4 { let n = u24_at(&hs, 1).unwrap(); if hs.len() >= 4 + n { break hs[..4 + n].to_vec(); } }
        };
        if sh[0] != 2 { return Err(TlsError::Protocol("not a ServerHello")); }
        let b = &sh[4..];
        if b.len() < 38 || b[0] != 3 || b[1] != 3 { return Err(TlsError::Protocol("bad ServerHello")); }
        const HRR: [u8; 32] = [0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65, 0xb8, 0x91, 0xc2, 0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e,
                               0x07, 0x9e, 0x09, 0xe2, 0xc8, 0xa8, 0x33, 0x9c];
        if b[2..34] == HRR { return Err(TlsError::Unsupported("the server asked for another key exchange (HelloRetryRequest)")); }
        let sid = b[34] as usize;
        let mut i = 35 + sid;
        if u16_at(b, i) != Some(0x1301) { return Err(TlsError::Unsupported("the server chose a cipher suite we did not offer")); }
        i += 2;
        if b.get(i) != Some(&0) { return Err(TlsError::Protocol("compression")); }
        i += 1;
        let ext_len = u16_at(b, i).ok_or(TlsError::Protocol("ServerHello extensions"))?;
        i += 2;
        let ext = b.get(i..i + ext_len).ok_or(TlsError::Protocol("ServerHello extensions"))?;
        let (mut version, mut server_key) = (0, None);
        let mut j = 0;
        while j + 4 <= ext.len() {
            let (ty, n) = (u16_at(ext, j).unwrap(), u16_at(ext, j + 2).unwrap());
            let data = ext.get(j + 4..j + 4 + n).ok_or(TlsError::Protocol("extension"))?;
            match ty {
                43 => version = u16_at(data, 0).unwrap_or(0),
                51 => { if u16_at(data, 0) != Some(0x1d) || u16_at(data, 2) != Some(32) || data.len() < 36 { return Err(TlsError::Unsupported("key share group")); } server_key = Some(<[u8; 32]>::try_from(&data[4..36]).unwrap()); }
                _ => {}
            }
            j += 4 + n;
        }
        if version != 0x0304 { return Err(TlsError::Unsupported("the server does not speak TLS 1.3")); }
        let server_key = server_key.ok_or(TlsError::Protocol("no key share"))?;
        transcript.update(&sh);
        let shared = x25519(&private, &server_key);
        if shared == [0u8; 32] { return Err(TlsError::Protocol("degenerate key share")); }
        let empty = sha256(&[]);
        let early = hkdf_extract(&[], &[0u8; 32]);
        let hs_secret = hkdf_extract(&expand_label(&early, "derived", &empty, 32), &shared);
        let th = transcript.clone().finish();
        let c_hs = expand_label(&hs_secret, "c hs traffic", &th, 32);
        let s_hs = expand_label(&hs_secret, "s hs traffic", &th, 32);
        tls.recv = Keys::new(&s_hs);
        tls.send = Keys::new(&c_hs);
        let mut buf = hs[sh.len()..].to_vec();            // handshake bytes that arrived after the ServerHello in the same record (rare)
        buf.clear();

        // the server's flight, encrypted
        let mut certs: Vec<Vec<u8>> = Vec::new();
        let mut signature: Vec<u8> = Vec::new();
        let mut got_cert = false;
        let finished_hash = loop {
            // a complete message in `buf`?
            if buf.len() >= 4 {
                let n = u24_at(&buf, 1).unwrap();
                if buf.len() >= 4 + n {
                    let msg: Vec<u8> = buf.drain(..4 + n).collect();
                    let body = &msg[4..];
                    match msg[0] {
                        8 => {}                                                    // EncryptedExtensions: nothing we need
                        11 => {
                            // certificate_request_context, then a list of (certificate, extensions)
                            let ctx = *body.first().ok_or(TlsError::Protocol("Certificate"))? as usize;
                            let list_len = u24_at(body, 1 + ctx).ok_or(TlsError::Protocol("Certificate"))?;
                            let list = body.get(4 + ctx..4 + ctx + list_len).ok_or(TlsError::Protocol("Certificate"))?;
                            let mut k = 0;
                            while k + 3 <= list.len() {
                                let n = u24_at(list, k).unwrap();
                                certs.push(list.get(k + 3..k + 3 + n).ok_or(TlsError::Protocol("Certificate"))?.to_vec());
                                let e = u16_at(list, k + 3 + n).ok_or(TlsError::Protocol("Certificate"))?;
                                k += 3 + n + 2 + e;
                            }
                            got_cert = true;
                        }
                        15 => {
                            if !got_cert { return Err(TlsError::Protocol("CertificateVerify before Certificate")); }
                            let scheme = u16_at(body, 0).ok_or(TlsError::Protocol("CertificateVerify"))? as u16;
                            let n = u16_at(body, 2).ok_or(TlsError::Protocol("CertificateVerify"))?;
                            signature = body.get(4..4 + n).ok_or(TlsError::Protocol("CertificateVerify"))?.to_vec();
                            let mut signed = alloc::vec![0x20u8; 64];
                            signed.extend_from_slice(b"TLS 1.3, server CertificateVerify");
                            signed.push(0);
                            signed.extend_from_slice(&transcript.clone().finish());
                            verify(&ServerProof { certs: &certs, scheme, signature: &signature, signed: &signed, host }).map_err(TlsError::Certificate)?;
                        }
                        20 => {
                            if signature.is_empty() { return Err(TlsError::Protocol("Finished without a certificate")); }
                            let key = expand_label(&s_hs, "finished", &[], 32);
                            let want = hmac_sha256(&key, &[&transcript.clone().finish()]);
                            let mut diff = body.len() ^ 32;
                            for (a, b) in want.iter().zip(body) { diff |= (a ^ b) as usize; }
                            if diff != 0 { return Err(TlsError::BadMac); }
                            transcript.update(&msg);
                            break transcript.clone().finish();
                        }
                        13 => return Err(TlsError::Unsupported("the server wants a client certificate")),
                        _ => return Err(TlsError::Protocol("unexpected handshake message")),
                    }
                    transcript.update(&msg);
                    continue;
                }
            }
            let (ty, body) = tls.read_record_decrypted()?;
            match ty {
                22 => buf.extend_from_slice(&body),
                21 => return Err(TlsError::Alert(*body.get(1).unwrap_or(&0))),
                _ => return Err(TlsError::Protocol("unexpected record in the handshake")),
            }
        };

        // our Finished, then the application keys
        let master = hkdf_extract(&expand_label(&hs_secret, "derived", &empty, 32), &[0u8; 32]);
        let c_ap = expand_label(&master, "c ap traffic", &finished_hash, 32);
        let s_ap = expand_label(&master, "s ap traffic", &finished_hash, 32);
        let verify_data = hmac_sha256(&expand_label(&c_hs, "finished", &[], 32), &[&finished_hash]);
        let mut fin = alloc::vec![20u8, 0, 0, 32];
        fin.extend_from_slice(&verify_data);
        tls.t.send(&[20, 3, 3, 0, 1, 1])?;                                          // change_cipher_spec, for middleboxes
        tls.write_record(22, &fin)?;
        tls.send = Keys::new(&c_ap);
        tls.recv = Keys::new(&s_ap);
        Ok(tls)
    }

    /// One record from the stream: its type and (still protected) body.
    fn read_record(&mut self) -> Result<(u8, Vec<u8>), TlsError> {
        loop {
            if self.raw.len() >= 5 {
                let n = u16_at(&self.raw, 3).unwrap();
                if n > MAX_PLAIN + 256 { return Err(TlsError::Protocol("record too long")); }
                if self.raw.len() >= 5 + n {
                    let ty = self.raw[0];
                    let body = self.raw[5..5 + n].to_vec();
                    self.raw.drain(..5 + n);
                    return Ok((ty, body));
                }
            }
            let mut b = [0u8; 4096];
            let n = self.t.recv(&mut b)?;
            if n == 0 { return Err(TlsError::Transport); }
            self.raw.extend_from_slice(&b[..n]);
        }
    }

    /// The next protected record, decrypted: its real type and content. Compatibility change_cipher_spec records are skipped.
    fn read_record_decrypted(&mut self) -> Result<(u8, Vec<u8>), TlsError> {
        loop {
            let header_start = self.raw.len();
            let _ = header_start;
            let (ty, mut body) = self.read_record()?;
            if ty == 20 { continue; }
            if ty != 23 { return Err(TlsError::Protocol("a plaintext record where a protected one was due")); }
            if body.len() < 17 { return Err(TlsError::Protocol("short record")); }
            let aad = [23u8, 3, 3, (body.len() >> 8) as u8, body.len() as u8];
            let tag = body.split_off(body.len() - 16);
            let nonce = self.recv.nonce();
            if !self.recv.aead.open(&nonce, &aad, &mut body, &tag) { return Err(TlsError::BadMac); }
            self.recv.seq += 1;
            while body.last() == Some(&0) { body.pop(); }
            let inner = body.pop().ok_or(TlsError::Protocol("empty record"))?;
            return Ok((inner, body));
        }
    }

    fn write_record(&mut self, inner_type: u8, data: &[u8]) -> Result<(), TlsError> {
        let mut body = data.to_vec();
        body.push(inner_type);
        let len = body.len() + 16;
        let aad = [23u8, 3, 3, (len >> 8) as u8, len as u8];
        let nonce = self.send.nonce();
        let tag = self.send.aead.seal(&nonce, &aad, &mut body);
        self.send.seq += 1;
        let mut rec = aad.to_vec();
        rec.extend_from_slice(&body);
        rec.extend_from_slice(&tag);
        self.t.send(&rec)
    }

    /// Send application data.
    pub fn write(&mut self, data: &[u8]) -> Result<(), TlsError> {
        for chunk in data.chunks(MAX_PLAIN) { self.write_record(23, chunk)?; }
        Ok(())
    }

    /// Application data into `buf`: how many bytes, 0 when the server has said goodbye (close_notify).
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, TlsError> {
        loop {
            if !self.app.is_empty() {
                let n = buf.len().min(self.app.len());
                for (d, s) in buf.iter_mut().zip(self.app.drain(..n)) { *d = s; }
                return Ok(n);
            }
            if self.closed { return Ok(0); }
            let (ty, body) = match self.read_record_decrypted() {
                Ok(r) => r,
                // a server that just closes the connection (no close_notify) after its answer ends the stream too
                Err(TlsError::Transport) => { self.closed = true; return Ok(0); }
                Err(e) => return Err(e),
            };
            match ty {
                23 => self.app.extend(body),
                21 => {
                    if body.get(1) == Some(&0) { self.closed = true; return Ok(0); }
                    return Err(TlsError::Alert(*body.get(1).unwrap_or(&0)));
                }
                22 => {
                    // after the handshake: session tickets (ignored) and key updates
                    let mut k = 0;
                    while k + 4 <= body.len() {
                        let n = u24_at(&body, k + 1).unwrap();
                        if body[k] == 24 {
                            let next = expand_label(&self.recv.secret, "traffic upd", &[], 32);
                            self.recv = Keys::new(&next);
                            if body.get(k + 4) == Some(&1) {
                                self.write_record(22, &[24, 0, 0, 1, 0])?;
                                let next = expand_label(&self.send.secret, "traffic upd", &[], 32);
                                self.send = Keys::new(&next);
                            }
                        }
                        k += 4 + n;
                    }
                }
                _ => return Err(TlsError::Protocol("unexpected record")),
            }
        }
    }

    /// Say goodbye (close_notify). The stream underneath is the caller's to close.
    pub fn close(&mut self) { let _ = self.write_record(21, &[1, 0]); }
    pub fn into_inner(self) -> T { self.t }
}

/// The check `connect`'s `verify` argument should be for a server that must prove its identity: the certificate chain
/// leads to one of `roots`, is valid at `now` (seconds since 1970) and is for the host, and the server signed the
/// handshake with the key of its certificate.
pub fn verify_server(p: &ServerProof, now: i64, roots: &[crate::x509::Cert]) -> Result<(), &'static str> {
    let leaf = crate::x509::verify_chain(p.certs, p.host, now, roots)?;
    if !crate::x509::check_tls_signature(&leaf.key, p.scheme, p.signed, p.signature) { return Err("the server's signature does not match its certificate"); }
    Ok(())
}
