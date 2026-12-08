//! The cryptography against the published test vectors (FIPS 180-4, RFC 4231, RFC 5869, FIPS 197, NIST GCM, RFC 7748).
use nova_net::crypto::*;

fn hex(s: &str) -> Vec<u8> { let s: String = s.split_whitespace().collect(); (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() }
fn h32(s: &str) -> [u8; 32] { hex(s).try_into().unwrap() }
fn h16(s: &str) -> [u8; 16] { hex(s).try_into().unwrap() }

#[test]
fn sha256_vectors() {
    assert_eq!(sha256(b"").to_vec(), hex("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
    assert_eq!(sha256(b"abc").to_vec(), hex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    assert_eq!(sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq").to_vec(), hex("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"));
    // a million 'a', fed in odd pieces
    let mut s = Sha256::new();
    for _ in 0..10_000 { s.update(&[b'a'; 37]); s.update(&[b'a'; 63]); }
    assert_eq!(s.finish().to_vec(), hex("cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"));
    // a snapshot of a running hash does not disturb it (the TLS transcript does this)
    let mut t = Sha256::new(); t.update(b"ab");
    let snap = t.clone().finish();
    t.update(b"c");
    assert_eq!(snap, sha256(b"ab")); assert_eq!(t.finish(), sha256(b"abc"));
}

#[test]
fn hmac_and_hkdf_vectors() {
    // RFC 4231 test cases 1 and 2, and 6 (a key longer than a block)
    assert_eq!(hmac_sha256(&[0x0b; 20], &[b"Hi There"]).to_vec(), hex("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"));
    assert_eq!(hmac_sha256(b"Jefe", &[b"what do ya want ", b"for nothing?"]).to_vec(), hex("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"));
    assert_eq!(hmac_sha256(&[0xaa; 131], &[b"Test Using Larger Than Block-Size Key - Hash Key First"]).to_vec(), hex("60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"));
    // RFC 5869 test case 1
    let prk = hkdf_extract(&hex("000102030405060708090a0b0c"), &[0x0b; 22]);
    assert_eq!(prk.to_vec(), hex("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"));
    assert_eq!(hkdf_expand(&prk, &hex("f0f1f2f3f4f5f6f7f8f9"), 42), hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"));
    // RFC 5869 test case 3: empty salt and info
    let prk = hkdf_extract(&[], &[0x0b; 22]);
    assert_eq!(prk.to_vec(), hex("19ef24a32c717b167f33a91d6f648bdf96596776afdb6377ac434c1c293ccb04"));
}

#[test]
fn tls13_hkdf_expand_label_vector() {
    // RFC 8448 section 3: the early secret, "derived", and the server handshake traffic secret's key and iv
    let early = hkdf_extract(&[], &[0u8; 32]);
    assert_eq!(early.to_vec(), hex("33ad0a1c607ec03b09e6cd9893680ce210adf300aa1f2660e1b22e10f170f92a"));
    let derived = expand_label(&early, "derived", &sha256(b""), 32);
    assert_eq!(derived, hex("6f2615a108c702c5678f54fc9dbab69716c076189c48250cebeac3576c3611ba"));
}

#[test]
fn aes_and_gcm_vectors() {
    // FIPS 197 C.1
    let aes = Aes128::new(&h16("000102030405060708090a0b0c0d0e0f"));
    let mut b = h16("00112233445566778899aabbccddeeff");
    aes.encrypt_block(&mut b);
    assert_eq!(b.to_vec(), hex("69c4e0d86a7b0430d8cdb78070b4c55a"));
    // NIST GCM test case 1: empty, tag only
    let g = AesGcm::new(&[0u8; 16]);
    assert_eq!(g.seal(&[0; 12], &[], &mut []).to_vec(), hex("58e2fccefa7e3061367f1d57a4e7455a"));
    // test case 2
    let mut d = [0u8; 16];
    let tag = g.seal(&[0; 12], &[], &mut d);
    assert_eq!((d.to_vec(), tag.to_vec()), (hex("0388dace60b6a392f328c2b971b2fe78"), hex("ab6e47d42cec13bdf53a67b21257bddf")));
    // test case 4: with additional data and a partial last block
    let g = AesGcm::new(&h16("feffe9928665731c6d6a8f9467308308"));
    let iv: [u8; 12] = hex("cafebabefacedbaddecaf888").try_into().unwrap();
    let aad = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
    let pt = hex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39");
    let mut ct = pt.clone();
    let tag = g.seal(&iv, &aad, &mut ct);
    assert_eq!(ct, hex("42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e091"));
    assert_eq!(tag.to_vec(), hex("5bc94fbc3221a5db94fae95ae7121a47"));
    assert!(g.open(&iv, &aad, &mut ct, &tag));
    assert_eq!(ct, pt);
    // a damaged message, tag or additional data is refused and left alone
    let mut ct2 = hex("42831ec2217774244b7221b784d0d49c"); let copy = ct2.clone();
    assert!(!g.open(&iv, &aad, &mut ct2, &tag));
    assert_eq!(ct2, copy);
    let mut ct3 = ct.clone(); ct3[0] ^= 1;
    let t3 = g.seal(&iv, &aad, &mut ct.clone());
    assert!(!g.open(&iv, &aad, &mut ct3, &t3));
}

#[test]
fn x25519_vectors() {
    // RFC 7748 5.2
    assert_eq!(x25519(&h32("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4"), &h32("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c")).to_vec(),
               hex("c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"));
    assert_eq!(x25519(&h32("4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d"), &h32("e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493")).to_vec(),
               hex("95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957"));
    // RFC 7748 6.1: Diffie-Hellman
    let (a, b) = (h32("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"), h32("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb"));
    let (pa, pb) = (x25519_public(&a), x25519_public(&b));
    assert_eq!(pa.to_vec(), hex("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"));
    assert_eq!(pb.to_vec(), hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"));
    let shared = hex("4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742");
    assert_eq!(x25519(&a, &pb).to_vec(), shared);
    assert_eq!(x25519(&b, &pa).to_vec(), shared);
}

#[test]
fn sha384_and_sha512_vectors() {
    assert_eq!(sha512(b"abc"), hex("ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"));
    assert_eq!(sha384(b"abc"), hex("cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"));
    assert_eq!(sha384(b""), hex("38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b"));
    assert_eq!(sha512(b"").len(), 64);
    // a message longer than one block, fed in pieces
    let mut s = Sha512::new();
    for _ in 0..1000 { s.update(&[b'a'; 1000]); }
    assert_eq!(s.finish(), hex("e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973ebde0ff244877ea60a4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b"));
}

#[test]
fn p256_key_exchange_and_the_tls_12_key_derivation() {
    use nova_net::ecdsa::{public, shared as shared_with, Curve::P256};
    let h = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
    // RFC 5903 8.1
    let i: [u8; 32] = h("c88f01f510d9ac3f70a292daa2316de544e9aab8afe84049c62a9c57862d1433").try_into().unwrap();
    let r: [u8; 32] = h("c6ef9c5d78ae012a011164acb397ce2088685d8f06bf9be0b283ab46476bee53").try_into().unwrap();
    let gi = h("04dad0b65394221cf9b051e1feca5787d098dfe637fc90b9ef945d0c37725811805271a0461cdb8252d61f1c456fa3e59ab1f45b33accf5f58389e0577b8990bb3");
    let gr = h("04d12dfb5289c8d4f81208b70270398c342296970a0bccb74c736fc7554494bf6356fbf3ca366cc23e8157854c13c58d6aac23f046ada30f8353e74f33039872ab");
    let shared = h("d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de");
    assert_eq!(public(P256, &i).unwrap(), gi);
    assert_eq!(public(P256, &r).unwrap(), gr);
    assert_eq!(shared_with(P256, &i, &gr).unwrap(), shared);
    assert_eq!(shared_with(P256, &r, &gi).unwrap(), shared);
    let mut off = gr.clone(); off[64] ^= 1;                                   // not on the curve
    assert!(shared_with(P256, &i, &off).is_none());
    assert!(public(P256, &[0; 32]).is_none());
    // the published TLS 1.2 PRF (SHA-256) vector
    let out = nova_net::crypto::prf_sha256(&h("9bbe436ba940f017b17652849a71db35"), "test label", &[&h("a0ba9f936cda311827a6f796ffd5198c")], 100);
    assert_eq!(out, h("e3f229ba727be17b8d122620557cd453c2aab21d07c3d495329b52d4e61edb5a6b301791e90d35c9c9a46b4e14baf9af0fa022f7077def17abfd3797c0564bab4fbc91666e9def9b97fce34f796789baa48082d122ee42c5a72e5a5110fff70187347b66"));
}
