fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_settings::shots::all(), moru_settings::shots::open)
}
