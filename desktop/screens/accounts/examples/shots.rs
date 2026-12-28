fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_accounts::shots::all(), moru_accounts::shots::open)
}
