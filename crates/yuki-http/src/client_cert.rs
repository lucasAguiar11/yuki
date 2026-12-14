//! Client certificate (mTLS) identity and the TLS backend that presents it.
//!
//! Servers like IIS (and many Brazilian government APIs) ask for the
//! certificate only after the request arrives, by renegotiating; rustls never
//! renegotiates, so those handshakes fail. macOS's TLS (native-tls) does, but
//! only takes PKCS#8 keys: PKCS#1/SEC1 keys stay on rustls.

use yuki_core::YukiError;

/// The identity and whether it needs the native backend.
pub(crate) fn identity(pem: &[u8]) -> Result<(reqwest::Identity, bool), YukiError> {
    let built = match pkcs8_parts(&String::from_utf8_lossy(pem)) {
        Some((certs, key)) => {
            reqwest::Identity::from_pkcs8_pem(certs.as_bytes(), key.as_bytes()).map(|i| (i, true))
        }
        None => reqwest::Identity::from_pem(pem).map(|i| (i, false)),
    };
    built.map_err(|e| {
        let root = std::iter::successors(Some(&e as &dyn std::error::Error), |s| s.source())
            .last()
            .unwrap_or(&e);
        // macOS answers errSecItemNotFound when no imported key pairs with the
        // certificate. Its message is localized and cryptic; the code isn't.
        let why = if format!("{root:?}").contains("code: -25300") {
            "the key doesn't match the certificate".to_string()
        } else {
            root.to_string()
        };
        YukiError::Http(format!("client certificate: {why}"))
    })
}

/// Certificates and PKCS#8 key as clean PEM (text outside the blocks, like
/// openssl's `Bag Attributes`, dropped: macOS rejects it). `None` without
/// both, or with a PKCS#1/SEC1 key.
fn pkcs8_parts(text: &str) -> Option<(String, String)> {
    let (mut certs, mut key) = (String::new(), None);
    for block in text.split("-----BEGIN ").skip(1) {
        let Some((label, rest)) = block.split_once("-----") else {
            continue;
        };
        let end = format!("-----END {label}-----");
        let Some(body) = rest.find(&end).map(|at| &rest[..at]) else {
            continue;
        };
        let pem = format!("-----BEGIN {label}-----{body}{end}\n");
        match label {
            "CERTIFICATE" => certs.push_str(&pem),
            "PRIVATE KEY" => key = Some(pem),
            "RSA PRIVATE KEY" | "EC PRIVATE KEY" => return None,
            _ => {}
        }
    }
    Some(certs).filter(|c| !c.is_empty()).zip(key)
}

#[cfg(test)]
mod tests {
    use super::pkcs8_parts;

    // Throwaway self-signed test cert and a PKCS#8 key from another pair.
    #[cfg(target_os = "macos")]
    const MISMATCHED: &str = "-----BEGIN CERTIFICATE-----
MIIC6jCCAdKgAwIBAgIUC5qtBbGmlHiXAaIxjNCLc80e2tYwDQYJKoZIhvcNAQEL
BQAwFDESMBAGA1UEAwwJeXVraS10ZXN0MCAXDTI2MTIxNDIxMzc0OFoYDzIxMjYx
MTIwMjEzNzQ4WjAUMRIwEAYDVQQDDAl5dWtpLXRlc3QwggEiMA0GCSqGSIb3DQEB
AQUAA4IBDwAwggEKAoIBAQDEl8nK+iGf3ybtF2A9CvWRqysUb+BmjSvfrRbjp0+R
HLVBXcHDoTT63dr4S0zFP0m54ukkLhPqCQYLKO9TMRDilYyYjIysuSswxeGld6op
dr2Y9IdMOFgMUUuLQnzXKvZtnryR25RTZQCFe9bbBKcMI4xu8dNR5TvbsbFZIxsQ
SZZWvaYZdmrNuGXuhTyXEhH+ioYYCsglJL/jhZEXSrLu5mnI+mjq7bWLK6fQVEcA
7ySRvez5e96w8sPNZoZB5wVNE5kNfdtOzAXsdnvtFT7MPUroACaPU1EFP5jkdsX3
qv+YQ9VK6Suv0dB7tEUvXBQ7e/vbCueaTu6ng2aCg6jXAgMBAAGjMjAwMB0GA1Ud
DgQWBBQrWB9/TG/stSvi1ZzuFhzmLPgskzAPBgNVHRMBAf8EBTADAQH/MA0GCSqG
SIb3DQEBCwUAA4IBAQCN9v+aWBYO0+kmVTQ6Y/As/1cQR0s4ijtbcu2zzw6EcWle
vVaOluxrXJXU6KOOxB8S/Ej2SGzqcdqL3oAs5/GOtrecLWnHY0HlFGLEEwNXRKSH
sd74JWd55xc66FwydE5Y2IuzM9TrpDRdrKDJEcOLNa1fv9rCgDz47Q5KRPwrrBa+
17Hww4d2hOaOg5BCJcw3d650OoGwdk5b8YL4ACzyb8xY14gOHcQ4Fxm4Gr63Uw/i
QKLrl/E+OuvoUX0nRuIh3ocvmdoh/yMjCdaGkUmVMxqw2gMHH+S7cYiJNkGR+YQO
uVsqVzdRoRuCmgpqajMTmd7NQPLHsH7PEsarcQp7
-----END CERTIFICATE-----
-----BEGIN PRIVATE KEY-----
MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQC8NgJuozm1NbTh
pWUQC9XvFNCyhjafuxFzXd8H15DFiBhknzDRVHLfV2tr2Zo1KrNXCeMQX7SGKzv5
IMsc+FbK+kX3mT4bv248Uy8zp4JPAhZgbxMGW+MDsQ0QQAWcD/3mxqhm0gqOGF+d
vcymKHJGRhSnDpA9rT821JQpMfSzbrsDi5wSj9qu04yMbEhJoEmYI3bbWCQ3pfCl
bpAHfWMZR9mgHCef8ifM8fU0/2xuQ+InocIKqLQLNKl2s2v8hE/fY6tGR3ZYf0+y
pq6NH6MW9IMF6T4tAgKBEAL3rzArZKgQ/WAavNS7iE+Cc97pRT7prIuk4CYHHPPE
bviykCCDAgMBAAECggEAExbLQlttw/JRiT1UNb9tkFUlIaY5LhQ0HeZcc5gqh85Y
4wO+WMze5cYhEAw+9ruA+wf2rrd2QNFrwMXRs/uAGhAuPoGdagUNcjLhq7SGo+rL
SDab0F5LdRllAMvthbmdf+WQOPV+upDASehxND0P8g6zk4oHmSnUKoR/DnqRng0l
Xa3DSCeIxJuAqr7YlBRrcNcWREsAdFM0SQeI8uHn37NRwQwIPgQJxr0fDnuSI/dW
vXx9snXMEakGqnkR4ptxHX5I3J7rDxjqYHRJ1C+xqYurIbTsVIihsju/j9AciyUI
EivrXT/+lzJEAyidwzQyXtmnP/BKy9FetFJJ7e7+4QKBgQDuudDYilvFsKPDIAq9
oCe21gAWpC+jfgwNhEY3hQ+RUO0OAK2I2vKaI92hL7e47nwalSmKGt2B2tJtQce3
LYbB+y6mR32bF9MOe5vIsIoWosAq833u6I6vEJivrJEAfgsduuNQd6pj5nIrZRLa
TZ+XtyhTBcvWrVPke9UvkY8NkQKBgQDJ1HNcby06xPHsYlkEhZ1pJ1TmdZQUwj3H
FSX1b7eLPajiLXqCf6m26smeowH3r6Jk6DEnYLJVmpnCXnLWNlkwWCf8/PLFLwjc
mmur9Rjiys8QzqvvHquMBWGStCg5fP43XsSKS90HTDbyVr10Jn1/8zzaAli4aWCD
fbYVYJfS0wKBgFqHotiLV5QXkXLMsuYIVycx7mSnrN0uTrnNgKdLUYUFEHCv9x8g
EMI9ea3Hn7+EyRF3oYIbAAdfiU8fk/I2VJU5gQ5TrCFlnocufvxTXnqJC6D+J7Kz
BHEFNTHhmjd6lRKYLd31E2vBF2i3crfQmgX50lPxrcRihJ7wCv94DqzRAoGAQAp8
bFkOlfZF+UafjlLDRslnJBUs3oVfytrIB5/iMnlnLBVYKS5O8K6BOSfqCOie87vF
VQRWsdjzbvw/Hf9yv2dJkPnGIpExE6agAZksw1Gs8F1TqvUlY7GVa1Jk7RDfLTyR
ynwV7yncyXqCdOd9rOrGZTqXYjR1nmN2MkRLCGcCgYBa7Wro7I1Pl4gW9K4fDaU7
/da9C8QeZYKW4hyt2/qACVkdvYVwL5IKWUZvTEsLRni4dX/hgFhtyHnUzXwqitqP
0wgV4W56uKf+H0J5gsubXLVFdV2yf+M5tHBFe7fv8g0IcI0HpE+3S56hJikyFqgm
RAkanC+Y2WlHrtBE2X4FxQ==
-----END PRIVATE KEY-----
";

    #[cfg(target_os = "macos")]
    #[test]
    fn a_key_from_another_pair_says_so() {
        let Err(e) = super::identity(MISMATCHED.as_bytes()) else {
            panic!("a mismatched pair must fail");
        };
        assert_eq!(
            e.to_string(),
            "http: client certificate: the key doesn't match the certificate"
        );
    }

    #[test]
    fn splits_chain_and_pkcs8_key_dropping_bag_attributes() {
        let pem = "Bag Attributes\n    localKeyID: 01\n-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n\
                   subject=CN=ca\n-----BEGIN CERTIFICATE-----\nB\n-----END CERTIFICATE-----\n\
                   Bag Attributes\n-----BEGIN PRIVATE KEY-----\nK\n-----END PRIVATE KEY-----\n";
        let (certs, key) = pkcs8_parts(pem).unwrap();
        assert_eq!(
            certs,
            "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n\
             -----BEGIN CERTIFICATE-----\nB\n-----END CERTIFICATE-----\n"
        );
        assert_eq!(
            key,
            "-----BEGIN PRIVATE KEY-----\nK\n-----END PRIVATE KEY-----\n"
        );
    }

    #[test]
    fn other_key_formats_and_missing_parts_stay_on_rustls() {
        let cert = "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n";
        let rsa = "-----BEGIN RSA PRIVATE KEY-----\nK\n-----END RSA PRIVATE KEY-----\n";
        let pkcs8 = "-----BEGIN PRIVATE KEY-----\nK\n-----END PRIVATE KEY-----\n";
        assert!(pkcs8_parts(&format!("{cert}{rsa}")).is_none());
        assert!(pkcs8_parts(cert).is_none());
        assert!(pkcs8_parts(pkcs8).is_none());
    }
}
