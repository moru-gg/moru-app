fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_browse::shots::all(), moru_browse::shots::open)
}
