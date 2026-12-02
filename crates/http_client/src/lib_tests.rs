use futures::executor::block_on;
use oauth2::AsyncHttpClient;

use super::*;

#[test]
fn signed_artifact_request_preserves_url_and_caller_headers() {
    let client = Client::new_external();
    let url =
        "https://artifacts.example.com/object?X-Amz-Signature=test%2Bsignature&x-id=PutObject";

    let request = client
        .put(url)
        .header("x-amz-checksum-crc32c", "EjRWeA==")
        .header(AUTHORIZATION, "AWS4-HMAC-SHA256 test-signature")
        .build()
        .unwrap()
        .wrapped;

    assert_eq!(request.url().as_str(), url);
    assert_eq!(request.headers().len(), 2);
    assert_eq!(request.headers()["x-amz-checksum-crc32c"], "EjRWeA==");
    assert_eq!(
        request.headers()[AUTHORIZATION],
        "AWS4-HMAC-SHA256 test-signature"
    );
}

#[test]
fn oauth_form_request_preserves_authentication_and_cookie_headers() {
    let client = Client::new();

    let request = client
        .post("https://oauth.example.com/token")
        .basic_auth("client", Some("secret"))
        .header(http::header::COOKIE, "session=opaque")
        .form(&[("grant_type", "refresh_token"), ("refresh_token", "a+b")])
        .build()
        .unwrap()
        .wrapped;

    assert_eq!(
        request.headers()[AUTHORIZATION],
        "Basic Y2xpZW50OnNlY3JldA=="
    );
    assert_eq!(request.headers()[http::header::COOKIE], "session=opaque");
    assert_eq!(
        request.headers()[http::header::CONTENT_TYPE],
        "application/x-www-form-urlencoded"
    );
    assert_eq!(request.headers().len(), 3);
    assert_eq!(
        request.body().unwrap().as_bytes().unwrap(),
        b"grant_type=refresh_token&refresh_token=a%2Bb"
    );
}

#[test]
fn invalid_request_url_returns_builder_error() {
    let client = Client::new();

    let error = client.get("not an absolute URL").build().err().unwrap();

    assert!(error.is_builder());
}

#[test]
fn response_error_preserves_status_and_headers() {
    let response = Response(reqwest::Response::from(
        http::Response::builder()
            .status(StatusCode::UNAUTHORIZED)
            .header(http::header::WWW_AUTHENTICATE, "Bearer")
            .body("token expired")
            .unwrap(),
    ));

    let error = response.error_for_status().err().unwrap();

    assert_eq!(error.source.status(), Some(StatusCode::UNAUTHORIZED));
    assert_eq!(error.headers[http::header::WWW_AUTHENTICATE], "Bearer");
    assert_eq!(error.body, None);
}

#[test]
fn response_error_with_body_preserves_service_error() {
    let response = Response(reqwest::Response::from(
        http::Response::builder()
            .status(StatusCode::TOO_MANY_REQUESTS)
            .header(http::header::RETRY_AFTER, "30")
            .body("try again later")
            .unwrap(),
    ));

    let error = block_on(response.error_for_status_with_body())
        .err()
        .unwrap();

    assert_eq!(error.source.status(), Some(StatusCode::TOO_MANY_REQUESTS));
    assert_eq!(error.headers[http::header::RETRY_AFTER], "30");
    assert_eq!(error.body.as_deref(), Some("try again later"));
}

#[test]
fn oauth_adapter_returns_request_conversion_error() {
    let client = Client::new();
    let request = http::Request::builder()
        .uri("/token")
        .body(Vec::new())
        .unwrap();

    let error = block_on(client.call(request)).unwrap_err();

    match error {
        oauth2::HttpClientError::Reqwest(source) => assert!(source.is_builder()),
        other => panic!("Expected request conversion error, got {other:?}"),
    }
}
