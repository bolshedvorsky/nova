//! The TLS 1.2 half of the client (RFC 5246), after a ServerHello that chose it: ephemeral elliptic curve Diffie-Hellman
//! (RFC 8422), AES-128-GCM records (RFC 5288), the extended master secret when the server has it (RFC 7627).
use super::*;

/// What the hellos settled.
pub(super) struct Hello { pub client_random: [u8; 32], pub server_random: [u8; 32], pub extended: bool, pub secrets: Secrets }

/// The next handshake message (in the clear), whole; `buf` holds what has arrived of it and of later ones.
fn message<T: Transport>(tls: &mut Tls<T>, buf: &mut Vec<u8>) -> Result<Vec<u8>, TlsError> {
    loop {
        if buf.len() >= 4 {
            let n = u24_at(buf, 1).unwrap();
            if n > 1 << 17 { return Err(TlsError::Protocol("handshake message too long")); }
            if buf.len() >= 4 + n { return Ok(buf.drain(..4 + n).collect()); }
        }
        let (ty, body) = tls.read_record()?;
        match ty {
            22 => buf.extend_from_slice(&body),
            21 => return Err(TlsError::Alert(*body.get(1).unwrap_or(&0))),
            _ => return Err(TlsError::Protocol("unexpected record in the handshake")),
        }
    }
}

fn keys(key: &[u8], salt: &[u8]) -> Keys {
    let key: [u8; 16] = key.try_into().unwrap();
    let mut iv = [0u8; 12];
    iv[..4].copy_from_slice(salt);
    Keys { aead: AesGcm::new(&key), iv, secret: [0; 32], seq: 0 }
}

/// The additional data of a record: its number, type, version and plaintext length.
fn aad(seq: u64, ty: u8, len: usize) -> [u8; 13] {
    let mut a = [0u8; 13];
    a[..8].copy_from_slice(&seq.to_be_bytes());
    a[8..11].copy_from_slice(&[ty, 3, 3]);
    a[11..].copy_from_slice(&(len as u16).to_be_bytes());
    a
}

/// A whole protected record: header, the explicit half of the nonce, ciphertext, tag.
pub(super) fn seal(k: &mut Keys, ty: u8, data: &[u8]) -> Vec<u8> {
    let mut nonce = k.iv;
    nonce[4..].copy_from_slice(&k.seq.to_be_bytes());
    let mut body = data.to_vec();
    let tag = k.aead.seal(&nonce, &aad(k.seq, ty, data.len()), &mut body);
    let len = 8 + body.len() + 16;
    let mut rec = alloc::vec![ty, 3, 3, (len >> 8) as u8, len as u8];
    rec.extend_from_slice(&nonce[4..]);
    rec.extend_from_slice(&body);
    rec.extend_from_slice(&tag);
    k.seq += 1;
    rec
}

pub(super) fn open(k: &mut Keys, ty: u8, body: Vec<u8>) -> Result<(u8, Vec<u8>), TlsError> {
    if body.len() < 24 { return Err(TlsError::Protocol("short record")); }
    let mut nonce = k.iv;
    nonce[4..].copy_from_slice(&body[..8]);
    let (data, tag) = body[8..].split_at(body.len() - 24);
    let mut data = data.to_vec();
    if !k.aead.open(&nonce, &aad(k.seq, ty, data.len()), &mut data, tag) { return Err(TlsError::BadMac); }
    k.seq += 1;
    Ok((ty, data))
}

/// From after the ServerHello to the server's Finished. `transcript` holds both hellos, `buf` whatever of the server's next
/// messages came with its hello.
pub(super) fn handshake<T: Transport>(tls: &mut Tls<T>, hello: Hello, mut transcript: Sha256, mut buf: Vec<u8>, host: &str,
                                      verify: &mut dyn FnMut(&ServerProof) -> Result<(), &'static str>) -> Result<(), TlsError> {
    const BAD: TlsError = TlsError::Protocol("bad handshake message");
    // Certificate
    let msg = message(tls, &mut buf)?;
    if msg[0] != 11 { return Err(TlsError::Protocol("no certificate")); }
    transcript.update(&msg);
    let body = &msg[4..];
    let list_len = u24_at(body, 0).ok_or(BAD)?;
    let list = body.get(3..3 + list_len).ok_or(BAD)?;
    let (mut certs, mut k) = (Vec::new(), 0);
    while k + 3 <= list.len() {
        let n = u24_at(list, k).unwrap();
        certs.push(list.get(k + 3..k + 3 + n).ok_or(BAD)?.to_vec());
        k += 3 + n;
    }
    // ServerKeyExchange: the server's one-time key, signed with its certificate's
    let msg = message(tls, &mut buf)?;
    if msg[0] != 12 { return Err(TlsError::Protocol("no key exchange from the server")); }
    transcript.update(&msg);
    let body = &msg[4..];
    if body.first() != Some(&3) { return Err(TlsError::Unsupported("the server's curve")); }       // a named curve
    let group = u16_at(body, 1).ok_or(BAD)? as u16;
    let end = 4 + *body.get(3).ok_or(BAD)? as usize;
    let server_key = body.get(4..end).ok_or(BAD)?;
    let scheme = u16_at(body, end).ok_or(BAD)? as u16;
    let n = u16_at(body, end + 2).ok_or(BAD)?;
    let signature = body.get(end + 4..end + 4 + n).ok_or(BAD)?;
    let mut signed = hello.client_random.to_vec();
    signed.extend_from_slice(&hello.server_random);
    signed.extend_from_slice(&body[..end]);
    verify(&ServerProof { certs: &certs, scheme, signature, signed: &signed, legacy: true, host }).map_err(TlsError::Certificate)?;
    // ServerHelloDone
    let msg = message(tls, &mut buf)?;
    match msg[0] { 14 => {} 13 => return Err(TlsError::Unsupported("the server wants a client certificate")), _ => return Err(BAD) }
    if !buf.is_empty() { return Err(BAD); }
    transcript.update(&msg);

    // our half of the key exchange, and the keys
    let shared = hello.secrets.exchange(group, server_key)?;
    let public = hello.secrets.public(group).ok_or(BAD)?;
    let mut cke = alloc::vec![16u8, 0, 0, public.len() as u8 + 1, public.len() as u8];
    cke.extend_from_slice(&public);
    transcript.update(&cke);
    let master = if hello.extended { prf_sha256(&shared, "extended master secret", &[&transcript.clone().finish()], 48) }
                 else { prf_sha256(&shared, "master secret", &[&hello.client_random, &hello.server_random], 48) };
    let block = prf_sha256(&master, "key expansion", &[&hello.server_random, &hello.client_random], 40);
    tls.send = keys(&block[..16], &block[32..36]);
    tls.recv = keys(&block[16..32], &block[36..40]);

    let mut rec = alloc::vec![22u8, 3, 3, 0, cke.len() as u8];
    rec.extend_from_slice(&cke);
    rec.extend_from_slice(&[20, 3, 3, 0, 1, 1]);                                         // change_cipher_spec
    let mut finished = alloc::vec![20u8, 0, 0, 12];
    finished.extend_from_slice(&prf_sha256(&master, "client finished", &[&transcript.clone().finish()], 12));
    transcript.update(&finished);
    rec.extend_from_slice(&seal(&mut tls.send, 22, &finished));
    tls.t.send(&rec)?;

    // the server's change_cipher_spec, then its Finished, protected
    match tls.read_record()? {
        (20, _) => {}
        (21, body) => return Err(TlsError::Alert(*body.get(1).unwrap_or(&0))),
        _ => return Err(TlsError::Protocol("no change of cipher")),
    }
    let (ty, body) = tls.read_record_decrypted()?;
    if ty != 22 || body.len() != 16 || body[..4] != [20, 0, 0, 12] { return Err(BAD); }
    let want = prf_sha256(&master, "server finished", &[&transcript.finish()], 12);
    let diff = want.iter().zip(&body[4..]).fold(0, |d, (a, b)| d | (a ^ b));
    if diff != 0 { return Err(TlsError::BadMac); }
    Ok(())
}
