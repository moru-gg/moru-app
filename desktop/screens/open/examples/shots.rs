fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_open::shots::all(), moru_open::shots::open)
}
