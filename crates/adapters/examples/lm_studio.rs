//! Explicitly list local models, or probe one supplied model ID.
use adapters::{CancellationToken, LmStudio};
use llm::{Error, ModelId};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let mut args = std::env::args().skip(1);
    let address = args.next().unwrap_or_else(|| "127.0.0.1:1234".to_owned());
    let api = LmStudio::new(address.parse().map_err(|_| Error::InvalidEndpoint)?)?;
    let cancel = CancellationToken::new();
    if let Some(id) = args.next() {
        let probe = api.probe(&ModelId::parse(&id)?, &cancel).await?;
        println!("{probe:?}");
    } else {
        for id in api.models(&cancel).await? {
            println!("{:?}", id.as_str());
        }
    }
    Ok(())
}
