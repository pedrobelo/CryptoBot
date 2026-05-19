use crate::exchanges::network::rest::rest_http::{ContentType, MockHttpTransport};
use serde::Serialize;

pub fn mock_get<H: PartialEq + Serialize + Send + 'static>(
    expected_url: String,
    expected_headers: H,
    response: String,
) -> MockHttpTransport {
    let expected_url = expected_url.to_string();
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .withf(move |actual_url, actual_headers| {
            actual_url == expected_url && actual_headers == &expected_headers
        })
        .returning(move |_, _: H| Ok(response.clone()));
    mock
}

pub fn mock_get_blind_return<H: Serialize + 'static>(response: String) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .returning(move |_, _: H| Ok(response.clone()));
    mock
}

pub fn mock_get_error<H: Serialize + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .returning(move |_, _: H| Err(anyhow::Error::msg("GetError")));
    mock
}

pub fn mock_get_bad_json<H: Serialize + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .returning(move |_, _: H| Ok("Some bad json".to_string()));
    mock
}

pub fn mock_post<H: PartialEq + Serialize + Send + 'static>(
    expected_url: String,
    expected_content_type: ContentType,
    expected_headers: H,
    expected_body: String,
    response: String,
) -> MockHttpTransport {
    let expected_url = expected_url.to_string();
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .withf(
            move |actual_url, actual_content_type, actual_headers, actual_body| {
                actual_url == expected_url
                    && actual_content_type == &expected_content_type
                    && actual_headers == &expected_headers
                    && actual_body == expected_body
            },
        )
        .returning(move |_, _, _: H, _| Ok(response.clone()));
    mock
}

pub fn mock_post_blind_return<H: Serialize + 'static>(response: String) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .returning(move |_, _, _: H, _| Ok(response.clone()));
    mock
}

pub fn mock_post_error<H: Serialize + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .returning(move |_, _, _: H, _| Err(anyhow::Error::msg("PostError")));
    mock
}

pub fn mock_post_bad_json<H: Serialize + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .returning(move |_, _, _: H, _| Ok("Some bad json".to_string()));
    mock
}
