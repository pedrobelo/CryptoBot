use crate::exchanges::network::rest::rest_http::{ContentType, MockHttpTransport};
use serde::Serialize;
use std::fmt::Debug;

pub fn mock_get<H: PartialEq + Serialize + Send + 'static + Debug>(
    expected_url: String,
    expected_headers: H,
    response: String,
) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .withf(move |actual_url, actual_headers| {
            assert_eq!(actual_url, expected_url);
            assert_eq!(actual_headers, &expected_headers);

            true
        })
        .return_once(move |_, _: H| Box::pin(async move { Ok(response.clone()) }));
    mock
}

pub fn mock_get_sequence<H: PartialEq + Serialize + Send + 'static + Debug>(
    calls: Vec<(String, H, String)>,
) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    let mut seq = mockall::Sequence::new();

    for (expected_url, expected_headers, response) in calls {
        mock.expect_get()
            .withf(move |actual_url, actual_headers| {
                actual_url == expected_url && actual_headers == &expected_headers
            })
            .return_once(move |_, _: H| Box::pin(async move { Ok(response.clone()) }))
            .once()
            .in_sequence(&mut seq); // ← enforces call order
    }
    mock
}

pub fn mock_get_custom_matcher<H: PartialEq + Serialize + Send + 'static + Debug, F>(
    matcher: F,
    response: String,
) -> MockHttpTransport
where
    F: Fn(&str, &H) -> bool + Send + 'static,
{
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .withf(move |actual_url, actual_headers| matcher(actual_url, actual_headers))
        .return_once(move |_, _: H| Box::pin(async move { Ok(response.clone()) }));
    mock
}

pub fn mock_get_sequence_custom_matcher<H: PartialEq + Serialize + Send + 'static + Debug>(
    calls: Vec<(Box<dyn Fn(&str, &H) -> bool + Send>, String)>,
) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    let mut seq = mockall::Sequence::new();
    for (matcher, response) in calls {
        mock.expect_get()
            .withf(move |actual_url, actual_headers| matcher(actual_url, actual_headers))
            .return_once(move |_, _: H| Box::pin(async move { Ok(response.clone()) }))
            .once()
            .in_sequence(&mut seq);
    }
    mock
}

pub fn mock_get_blind_return<H: Serialize + Send + 'static>(response: String) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .return_once(move |_, _: H| Box::pin(async move { Ok(response.clone()) }));
    mock
}

pub fn mock_get_error<H: Serialize + Send + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .return_once(move |_, _: H| Box::pin(async move { Err(anyhow::Error::msg("GetError")) }));
    mock
}

pub fn mock_get_bad_json<H: Serialize + Send + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_get()
        .return_once(move |_, _: H| Box::pin(async move { Ok("Some bad json".to_string()) }));
    mock
}

pub fn mock_post<H: PartialEq + Serialize + Send + 'static + Debug>(
    expected_url: String,
    expected_content_type: ContentType,
    expected_headers: H,
    expected_body: String,
    response: String,
) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .withf(
            move |actual_url, actual_content_type, actual_headers, actual_body| {
                assert_eq!(actual_url, expected_url);
                assert_eq!(actual_content_type, &expected_content_type);
                assert_eq!(actual_headers, &expected_headers);
                assert_eq!(
                    actual_body,
                    expected_body
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .collect::<String>()
                );

                true
            },
        )
        .return_once(move |_, _, _: H, _| Box::pin(async move { Ok(response.clone()) }));
    mock
}

pub fn mock_post_custom_matcher<H: PartialEq + Serialize + Send + 'static + Debug, F>(
    matcher: F,
    response: String,
) -> MockHttpTransport
where
    F: Fn(&str, &ContentType, &H, &str) -> bool + Send + 'static,
{
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .withf(
            move |actual_url, actual_content_type, actual_headers, actual_body| {
                matcher(actual_url, actual_content_type, actual_headers, actual_body)
            },
        )
        .return_once(move |_, _, _: H, _| Box::pin(async move { Ok(response.clone()) }));
    mock
}

pub fn mock_post_blind_return<H: Serialize + Send + 'static>(
    response: String,
) -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .return_once(move |_, _, _: H, _| Box::pin(async move { Ok(response.clone()) }));
    mock
}

pub fn mock_post_error<H: Serialize + Send + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post().return_once(move |_, _, _: H, _| {
        Box::pin(async move { Err(anyhow::Error::msg("PostError")) })
    });
    mock
}

pub fn mock_post_bad_json<H: Serialize + Send + 'static>() -> MockHttpTransport {
    let mut mock = MockHttpTransport::new();
    mock.expect_post()
        .return_once(move |_, _, _: H, _| Box::pin(async move { Ok("Some bad json".to_string()) }));
    mock
}
