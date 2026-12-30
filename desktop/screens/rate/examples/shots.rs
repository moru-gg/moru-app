fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_rate::shots::all(), moru_rate::shots::open)
}
