fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_export::shots::all(), moru_export::shots::open)
}
