use jiff::civil::date;
use library_api::{BookDraft, Genre, Library, LibraryStore, MemberDraft};
use std::sync::Arc;
use tokio::sync::Barrier;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn loan_request_race_test() {
    let state = Arc::new(Library::new());
    let workers = 50;
    let barrier = Arc::new(Barrier::new(workers));
    let today = date(2026, 1, 1);

    let book_id = state
        .add_book(BookDraft {
            isbn: 9780441172719,
            title: "Dune".to_string(),
            author: "Frank Herbert".to_string(),
            language: "English".to_string(),
            page_count: 412,
            publisher: "Ace".to_string(),
            genre: Genre::Mystery,
        })
        .await
        .expect("book should be added");

    let mut handles = Vec::with_capacity(workers);
    for i in 0..workers {
        let member_id = state
            .add_member(MemberDraft {
                email: format!("member{i}@example.com"),
                name: format!("Member {i}"),
            })
            .await
            .expect("member should be added");
        let state = Arc::clone(&state);
        let barrier = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            state.loan(book_id, member_id, today).await
        }));
    }

    let mut successes = 0;
    let mut failures = 0;
    for handle in handles {
        match handle.await.expect("task panicked") {
            Ok(_) => successes += 1,
            Err(_) => failures += 1,
        }
    }

    assert_eq!(successes, 1, "exactly one loan should succeed");
    assert_eq!(failures, workers - 1);
    assert!(!state.is_book_available(book_id).await.unwrap());
}
