use duplex_channel::{IncomingStream, Responder, StreamResponder};

pub struct CalculatorStreamFixture;

impl CalculatorStreamFixture {
    pub async fn count_to<S>(end: u32, start: S, responder: StreamResponder<S, u64, u32>) {
        let mut items = responder.start(start);

        for number in 1..=end {
            if items.send(number).await.is_err() {
                return;
            }
        }

        items.end((1..=u64::from(end)).sum());
    }

    pub async fn sum_terms((mut terms, responder): (IncomingStream<(), i64>, Responder<i64>)) {
        let mut sum = 0;

        while let Some(term) = terms.next().await {
            match term {
                Ok(term) => sum += term,
                Err(_) => return,
            }
        }

        responder.respond(sum);
    }
}
