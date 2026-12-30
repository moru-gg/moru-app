use super::sample::World;
use crate::world::remembers;

const TASKS: &str = "#The first night\nLight a lamp\n§7Feed the fire\nFly\n- [ ] Hang it up\n";
const TRANSLATED: &str = "#첫날 밤\n등불 켜기\n§7불 지피기\n날기\n- [ ] 걸어 두기\n";

#[test]
fn a_world_knows_what_is_done_by_the_words_of_a_list() {
    let knows = |fill: &dyn Fn(&World)| {
        let world = World::new(3465, "1.20.1", "");
        fill(&world);
        let saves = world.root.parent().unwrap();
        let knows = |after: &str| remembers(saves, TASKS.as_bytes(), after.as_bytes());
        assert!(!knows(TASKS));
        knows(TRANSLATED)
    };
    for done in [
        r#"{data: {ann: ["Fly", "Light a lamp"]}}"#,
        r#"{data: {ann: ["§7Feed the fire"]}}"#,
        r#"{data: {"Hang it up": 1b}}"#,
        r#"{data: {ann: "Fly|Light a lamp|"}}"#,
        r#"{data: {ann: '{"done": ["Light a lamp"]}'}}"#,
    ] {
        assert!(knows(&|world| world.data("data/lamps.dat", done)), "{done}");
    }
    let json = r#"{"ann": ["Light a lamp"]}"#;
    assert!(knows(&|world| world.file("lamps/ann.json", json)));
    // The words of others, and one that anything can be called.
    for other in [
        r#"{data: {ann: ["Dig a hole"]}}"#,
        r#"{data: {Fly: 1b, ann: ["Fly"]}}"#,
    ] {
        assert!(
            !knows(&|world| world.data("data/lamps.dat", other)),
            "{other}"
        );
    }
}
