fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_first::shots::all(), moru_first::shots::open)
}
