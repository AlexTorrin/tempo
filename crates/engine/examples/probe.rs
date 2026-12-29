use std::path::PathBuf;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), engine::Error> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or(engine::Error::Executable)?;
    let result = engine::probe(&PathBuf::from(path), engine::Settings::default()).await?;
    println!("{result:?}");
    Ok(())
}
