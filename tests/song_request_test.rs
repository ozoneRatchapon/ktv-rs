use app::song_request::RequestOutcome;

#[test]
fn the_workers_answer_becomes_what_the_booth_says() {
    assert_eq!(RequestOutcome::from_answer(200, r#"{"state":"pending","title":"เพลง"}"#), RequestOutcome::Pending { title: "เพลง".into() });
    assert_eq!(RequestOutcome::from_answer(200, r#"{"state":"approved","title":"เพลง"}"#), RequestOutcome::Approved { title: "เพลง".into() });
    assert_eq!(RequestOutcome::from_answer(200, "oops"), RequestOutcome::Failed);
    assert_eq!(RequestOutcome::from_answer(400, ""), RequestOutcome::BadLink);
    assert_eq!(RequestOutcome::from_answer(422, ""), RequestOutcome::NotEmbeddable);
    assert_eq!(RequestOutcome::from_answer(429, ""), RequestOutcome::Full);
    assert_eq!(RequestOutcome::from_answer(503, ""), RequestOutcome::Failed);
    assert!(RequestOutcome::Pending { title: "เพลง".into() }.message().contains("“เพลง”"));
}
