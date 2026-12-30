//! List local models, probe one ID or explicitly generate a synthetic draft.
use adapters::{CancellationToken, LmStudio};
use llm::{Error, LocalRoute, LocalRoutes, ModelId, Task};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let mut args = std::env::args().skip(1);
    let address = args.next().unwrap_or_else(|| "127.0.0.1:1234".to_owned());
    let api = LmStudio::new(address.parse().map_err(|_| Error::InvalidEndpoint)?)?;
    let cancel = CancellationToken::new();
    if let Some(id) = args.next() {
        let model = ModelId::parse(&id)?;
        let probe = api.probe(&model, &cancel).await?;
        println!("{probe:?}");
        if args.next().as_deref() == Some("--draft") {
            let routes = LocalRoutes {
                explain: Some(LocalRoute {
                    model,
                    mode: probe.mode,
                    max_tokens: 256,
                }),
                summarize: None,
            };
            let result = api
                .generate(
                    &routes,
                    Task::Explain,
                    "A knight attacks two pieces at once. This is called a fork.",
                    &cancel,
                )
                .await;
            println!("{:?}", result.diagnostics);
            result.diagnostics.outcome?;
        }
    } else {
        for id in api.models(&cancel).await? {
            println!("{:?}", id.as_str());
        }
    }
    Ok(())
}
