//! A TLS client, the part `wget https://` needs. TLS 1.3 (RFC 8446) here, TLS 1.2 (RFC 5246) for older servers in `v12`.
//! AES-128-GCM only, key exchange on X25519, P-256 or P-384, no session resumption, no client certificates. It checks the server's
//! Finished message, so the peer holds the key exchange's secret; WHO the peer is (its certificate chain and signature) is
//! left to the caller: `connect` hands the certificates and the signature to a `verify` function and goes on only when that
//! says yes. Generic over the byte stream underneath, so it is tested on the host against a real TLS server.
use crate::crypto::*;
use crate::ecdsa::{self, Curve};
use alloc::collections::VecDeque;
use alloc::vec::Vec;

mod v12;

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
    /// The peer sent something that is no valid TLS.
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
    /// What the signature covers: in TLS 1.3 the context string and the transcript up to the Certificate (RFC 8446 4.4.3),
    /// in TLS 1.2 the two random values and the server's key exchange parameters.
    pub signed: &'a [u8],
    /// The handshake is TLS 1.2 (its signatures follow other rules).
    pub legacy: bool,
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
    /// TLS 1.2: records are protected differently.
    legacy: bool,
}

fn u16_at(b: &[u8], i: usize) -> Option<usize> { Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize) }
fn u24_at(b: &[u8], i: usize) -> Option<usize> { Some(((*b.get(i)? as usize) << 16) | ((*b.get(i + 1)? as usize) << 8) | *b.get(i + 2)? as usize) }

/// The groups offered, the preferred one first.
const GROUPS: [u16; 3] = [0x1d, 0x17, 0x18];              // x25519, secp256r1, secp384r1

/// Our one-time keys, one for each group, so that no server has to ask for another.
struct Secrets { x25519: [u8; 32], p256: [u8; 32], p384: [u8; 48] }

impl Secrets {
    fn public(&self, group: u16) -> Option<Vec<u8>> {
        match group {
            0x1d => Some(x25519_public(&self.x25519).to_vec()),
            0x17 => ecdsa::public(Curve::P256, &self.p256),
            0x18 => ecdsa::public(Curve::P384, &self.p384),
            _ => None,
        }
    }
    /// The shared secret with the server's public key on `group`.
    fn exchange(&self, group: u16, server: &[u8]) -> Result<Vec<u8>, TlsError> {
        let shared = match group {
            0x1d => <[u8; 32]>::try_from(server).ok().map(|k| x25519(&self.x25519, &k)).filter(|s| *s != [0u8; 32]).map(|s| s.to_vec()),
            0x17 => ecdsa::shared(Curve::P256, &self.p256, server),
            0x18 => ecdsa::shared(Curve::P384, &self.p384, server),
            _ => return Err(TlsError::Unsupported("the server's curve")),
        };
        shared.ok_or(TlsError::Protocol("bad key share"))
    }
}

fn client_hello(random: &[u8; 32], session: &[u8; 32], shares: &[(u16, Vec<u8>)], host: &str) -> Vec<u8> {
    let mut ext = Vec::new();
    // server_name
    if !host.is_empty() {
        let n = host.len();
        ext.extend_from_slice(&[0, 0]); ext.extend_from_slice(&((n + 5) as u16).to_be_bytes());
        ext.extend_from_slice(&((n + 3) as u16).to_be_bytes()); ext.push(0); ext.extend_from_slice(&(n as u16).to_be_bytes()); ext.extend_from_slice(host.as_bytes());
    }
    ext.extend_from_slice(&[0, 10, 0, 8, 0, 6]);                                        // supported_groups
    for g in GROUPS { ext.extend_from_slice(&g.to_be_bytes()); }
    // signature_algorithms: ecdsa with SHA-256/384/512, rsa_pss_rsae_sha256/384/512, rsa_pkcs1_sha256/384/512 (certificates, TLS 1.2)
    ext.extend_from_slice(&[0, 13, 0, 20, 0, 18, 4, 3, 5, 3, 6, 3, 8, 4, 8, 5, 8, 6, 4, 1, 5, 1, 6, 1]);
    ext.extend_from_slice(&[0, 43, 0, 5, 4, 3, 4, 3, 3]);                                // supported_versions: TLS 1.3, 1.2
    ext.extend_from_slice(&[0, 11, 0, 2, 1, 0]);                                         // ec_point_formats: uncompressed
    ext.extend_from_slice(&[0, 23, 0, 0]);                                               // extended_master_secret (TLS 1.2)
    ext.extend_from_slice(&[0xff, 1, 0, 1, 0]);                                          // renegotiation_info: this is the first
    let list: usize = shares.iter().map(|(_, k)| 4 + k.len()).sum();                     // key_share
    ext.extend_from_slice(&[0, 51]); ext.extend_from_slice(&((list + 2) as u16).to_be_bytes()); ext.extend_from_slice(&(list as u16).to_be_bytes());
    for (group, key) in shares {
        ext.extend_from_slice(&group.to_be_bytes()); ext.extend_from_slice(&(key.len() as u16).to_be_bytes()); ext.extend_from_slice(key);
    }
    let mut body = Vec::new();
    body.extend_from_slice(&[3, 3]); body.extend_from_slice(random);
    body.push(32); body.extend_from_slice(session);
    // TLS_AES_128_GCM_SHA256, and for TLS 1.2 ECDHE_ECDSA and ECDHE_RSA with AES_128_GCM_SHA256
    body.extend_from_slice(&[0, 6, 0x13, 0x01, 0xc0, 0x2b, 0xc0, 0x2f]);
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
        let (mut crandom, mut session) = ([0u8; 32], [0u8; 32]);
        let mut secrets = Secrets { x25519: [0; 32], p256: [0; 32], p384: [0; 48] };
        random(&mut crandom); random(&mut session);
        random(&mut secrets.x25519); random(&mut secrets.p256); random(&mut secrets.p384);
        let mut shares = Vec::new();
        for g in GROUPS { shares.push((g, secrets.public(g).ok_or(TlsError::Protocol("no random numbers"))?)); }
        let hello = client_hello(&crandom, &session, &shares, host);
        let mut transcript = Sha256::new();
        transcript.update(&hello);
        let mut tls = Tls { t, raw: Vec::new(), app: VecDeque::new(), send: Keys::new(&[0; 32]), recv: Keys::new(&[0; 32]), closed: false, legacy: false };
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
        let suite = u16_at(b, i).ok_or(TlsError::Protocol("bad ServerHello"))?;
        i += 2;
        if b.get(i) != Some(&0) { return Err(TlsError::Protocol("compression")); }
        i += 1;
        // a TLS 1.2 server may send no extensions at all
        let ext = match u16_at(b, i) { Some(n) => b.get(i + 2..i + 2 + n).ok_or(TlsError::Protocol("ServerHello extensions"))?, None => &[] };
        let (mut version, mut server_key, mut extended) = (0x0303, None, false);
        let mut j = 0;
        while j + 4 <= ext.len() {
            let (ty, n) = (u16_at(ext, j).unwrap(), u16_at(ext, j + 2).unwrap());
            let data = ext.get(j + 4..j + 4 + n).ok_or(TlsError::Protocol("extension"))?;
            match ty {
                23 => extended = true,
                43 => version = u16_at(data, 0).unwrap_or(0),
                51 => server_key = Some((u16_at(data, 0).unwrap_or(0), data.get(4..4 + u16_at(data, 2).unwrap_or(0)).ok_or(TlsError::Protocol("key share"))?)),
                0xff01 => { if data != [0] { return Err(TlsError::Protocol("renegotiation")); } }
                _ => {}
            }
            j += 4 + n;
        }
        if version == 0x0303 {
            // a server that knows TLS 1.3 marks its random value when asked for less: somebody changed our hello
            if &b[26..33] == b"DOWNGRD" && b[33] <= 1 { return Err(TlsError::Protocol("the connection was forced down to an older TLS")); }
            if suite != 0xc02b && suite != 0xc02f { return Err(TlsError::Unsupported("the server chose a cipher suite we did not offer")); }
            let hello = v12::Hello { client_random: crandom, server_random: b[2..34].try_into().unwrap(), extended, secrets };
            transcript.update(&sh);
            tls.legacy = true;
            v12::handshake(&mut tls, hello, transcript, hs[sh.len()..].to_vec(), host, verify)?;
            return Ok(tls);
        }
        if version != 0x0304 { return Err(TlsError::Unsupported("the server speaks neither TLS 1.3 nor 1.2")); }
        if suite != 0x1301 { return Err(TlsError::Unsupported("the server chose a cipher suite we did not offer")); }
        let (group, server_key) = server_key.ok_or(TlsError::Protocol("no key share"))?;
        transcript.update(&sh);
        let shared = secrets.exchange(group as u16, server_key)?;
        let empty = sha256(&[]);
        let early = hkdf_extract(&[], &[0u8; 32]);
        let hs_secret = hkdf_extract(&expand_label(&early, "derived", &empty, 32), &shared);
        let th = transcript.clone().finish();
        let c_hs = expand_label(&hs_secret, "c hs traffic", &th, 32);
        let s_hs = expand_label(&hs_secret, "s hs traffic", &th, 32);
        tls.recv = Keys::new(&s_hs);
        tls.send = Keys::new(&c_hs);
        let mut buf = Vec::new();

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
                            verify(&ServerProof { certs: &certs, scheme, signature: &signature, signed: &signed, legacy: false, host }).map_err(TlsError::Certificate)?;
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

    /// "1.3" or "1.2".
    pub fn version(&self) -> &'static str { if self.legacy { "1.2" } else { "1.3" } }

    /// The next protected record, decrypted: its real type and content. Compatibility change_cipher_spec records are skipped.
    fn read_record_decrypted(&mut self) -> Result<(u8, Vec<u8>), TlsError> {
        loop {
            let (ty, mut body) = self.read_record()?;
            if self.legacy { return v12::open(&mut self.recv, ty, body); }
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
        if self.legacy { let rec = v12::seal(&mut self.send, inner_type, data); return self.t.send(&rec); }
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
                // TLS 1.2: a request to renegotiate, which a client may leave unanswered
                22 if self.legacy => {}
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
    let check = if p.legacy { crate::x509::check_tls12_signature } else { crate::x509::check_tls_signature };
    if !check(&leaf.key, p.scheme, p.signed, p.signature) { return Err("the server's signature does not match its certificate"); }
    Ok(())
}
