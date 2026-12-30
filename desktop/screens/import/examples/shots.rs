fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_import::shots::all(), moru_import::shots::open)
}
