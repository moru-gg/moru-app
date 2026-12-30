fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(moru_workbench::shots::all(), moru_workbench::shots::open)
}
