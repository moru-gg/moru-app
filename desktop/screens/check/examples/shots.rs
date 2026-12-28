fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_check::shots::all(), moru_check::shots::open)
}
