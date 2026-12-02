use crate::ReceiveArgs;

pub fn receive(args: &ReceiveArgs) -> anyhow::Result<()> {
    println!("{:?}", args);
    Ok(())
}
