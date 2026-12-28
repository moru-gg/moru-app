fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_create::shots::all(), moru_create::shots::open)
}
