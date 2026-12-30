fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_downloads::shots::all(), moru_downloads::shots::open)
}
