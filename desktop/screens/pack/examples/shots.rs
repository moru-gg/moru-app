fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_pack::shots::all(), moru_pack::shots::open)
}
