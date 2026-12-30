"""The 0.1.0 option surface: hide, types, groups, dimensions and the extra result fields."""

import json
import math
import re
from pathlib import Path

import kosmeo
import pytest

EDGES = [(0, 1), (1, 2), (2, 0), (2, 3)]


def test_the_result_carries_the_layer_and_group_fields():
    out = kosmeo.layout(4, EDGES, "tree")
    assert out["layer"] == [0, 0, 0, 0]
    assert out["opacity"] == [1.0, 1.0, 1.0, 1.0]
    assert out["derived"] == []
    assert out["hidden"] is None
    assert out["group_bounds"] == []
    assert all(len(p) == 2 for p in out["positions"])


K5 = [(a, b) for a in range(5) for b in range(a + 1, 5)]


def test_hide_auto_and_by_name_return_the_hidden_type_and_its_candidates():
    # K5 crosses in every straight-line drawing, so auto finds an edge type to hide
    typed = {
        "types": ["Person", "Knows", "Likes"],
        "node_types": [0] * 5,
        "edge_types": [1 + e % 2 for e in range(10)],
    }
    auto = kosmeo.layout(5, K5, "classic", hide="auto", **typed)["hidden"]
    assert auto["kind"] in ("node", "edge") and isinstance(auto["type"], str)
    keys = {"kind", "type", "score", "hidden_nodes", "eligible"}
    assert auto["candidates"] and all(set(c) == keys for c in auto["candidates"])
    named = kosmeo.layout(5, K5, "classic", hide={"edge": "Knows"}, **typed)
    assert (named["hidden"]["kind"], named["hidden"]["type"], named["hidden"]["hidden_nodes"]) == (
        "edge",
        "Knows",
        0,
    )
    assert named["layer"] == [0] * 5


def test_hide_takes_lists_of_names():
    typed = {
        "types": ["Person", "Knows", "Likes", "Place", "City"],
        "node_types": [0, 0, 0, 3, 4],
        "edge_types": [1 + e % 2 for e in range(10)],
    }

    def hidden(hide):
        out = kosmeo.layout(5, K5, "classic", hide=hide, **typed)
        return out, [(h["kind"], h["type"]) for h in out["hidden_types"]]

    both, names = hidden({"node": ["Place", "City"], "edge": "Likes"})
    assert names == [("node", "Place"), ("node", "City"), ("edge", "Likes")]
    assert both["layer"] == [0, 0, 0, -1, -1]
    assert both["hidden"]["type"] == "Place" and set(both["chosen"]["hide"]) == {"reason"}
    one, names = hidden({"node": "Place"})
    assert names == [("node", "Place")]
    # a list of one name is that name, and a name twice is hidden once
    for same in (["Place"], ["Place", "Place"], ("Place",)):
        out, listed = hidden({"node": same})
        assert (out["positions"], listed) == (one["positions"], names)
    # empty lists hide nothing, as an absent key
    assert hidden({"node": [], "edge": []})[0]["hidden"] is None
    for hide, match in [
        ({"node": ["Place", "Town"]}, 'hide.node: no type named "Town"'),
        ({"node": ["Place", "Knows"]}, 'no node has type "Knows"'),
        ({"edge": ["Knows", "City"]}, 'no edge has type "City"'),
        ({"node": ["Place", 4]}, "hide is"),
        ({"node": 4}, "hide is"),
        ({"nodes": ["Place"]}, "hide is"),
    ]:
        with pytest.raises(ValueError, match=match):
            hidden(hide)


def test_hide_names_are_checked():
    with pytest.raises(ValueError, match="no type named"):
        kosmeo.layout(4, EDGES, "classic", types=["Person"], hide={"node": "Place"})
    with pytest.raises(ValueError, match="hide is"):
        kosmeo.layout(4, EDGES, "classic", hide="sometimes")
    # a type nothing carries would hide nothing: a typo, refused
    with pytest.raises(ValueError, match='no node has type "Knows"'):
        kosmeo.layout(
            4,
            EDGES,
            "classic",
            types=["Person", "Knows"],
            node_types=[0] * 4,
            hide={"node": "Knows"},
        )
    with pytest.raises(ValueError) as past:
        kosmeo.layout(4, EDGES, "classic", types=["Person", "Knows"], node_types=[0, 0, 0, 2])
    assert coded(past)[0] == "OptionOutOfRange"
    assert coded(past)[1]["option"] == "node_types"
    # an explicitly empty list of names leaves no index to point at
    with pytest.raises(ValueError) as none:
        kosmeo.layout(4, EDGES, "classic", types=[], node_types=[0, 0, 0, 0])
    assert coded(none)[1]["option"] == "node_types"


def test_a_3d_name_with_dimensions_2_is_refused():
    with pytest.raises(NotImplementedError) as refused:
        kosmeo.layout(4, EDGES, "ball", dimensions=2)
    assert coded(refused) == ("Unsupported", {"option": "dimensions", "layout": "ball"})
    assert len(kosmeo.layout(4, EDGES, "ball")["positions"]) == 4


def test_groups_and_dimensions_are_checked():
    with pytest.raises(ValueError, match="group"):
        kosmeo.layout(4, EDGES, "classic", group=[0, 1])
    with pytest.raises(ValueError, match="dimensions"):
        kosmeo.layout(4, EDGES, "classic", dimensions=4)


def test_the_measures_hold_angular_resolution_and_the_spread_of_edge_lengths():
    # A star of three by classic: near 120 degrees apart and evenly long
    star = [(0, 1), (0, 2), (0, 3)]
    flat = kosmeo.layout(4, star, "classic")["measures"]
    assert 0.8 < flat["angular_resolution"] <= 1.0 and 0.0 <= flat["spread"] < 0.2
    # The angles are measured in the plane only
    space = kosmeo.layout(4, star, "classic", dimensions=3)["measures"]
    assert space["angular_resolution"] == 0.0 and 0.0 <= space["spread"] < 0.2


def test_the_result_names_the_preset_that_drew_it():
    out = kosmeo.layout(4, EDGES, "tree")
    assert (out["drawn_as"], out["drawn_reason"]) == ("tree", "")
    ring = [(v, (v + 1) % 1000) for v in range(1000)]
    routed = kosmeo.layout(1000, ring, "springs", measures=False)
    assert routed["drawn_as"] == "classic" and routed["drawn_reason"]
    assert "springs" in kosmeo.PRESETS and len(kosmeo.PRESETS) == 12
    assert out["hide_candidates"] == [] and out["hidden_types"] == []


def test_auto_never_hides_a_graphs_only_edge_type():
    # K5 under one edge type: hiding it would leave no edge, so nothing is hidden and the score is still listed
    out = kosmeo.layout(5, K5, "classic", hide="auto", types=["EDGE"], edge_types=[0] * 10)
    assert out["hidden"] is None and out["hidden_types"] == []
    assert [(c["type"], c["eligible"]) for c in out["hide_candidates"]] == [("EDGE", False)]


def test_chosen_reports_and_options_pin_the_automatic_choices():
    tree = kosmeo.layout(4, EDGES, "tree")
    assert tree["chosen"]["engine"] == "layered" and tree["chosen"]["leaf_stacking"] is not None
    flat = kosmeo.layout(4, EDGES, "tree", leaf_stacking=False)
    assert flat["chosen"]["leaf_stacking"] is None
    routed = kosmeo.layout(4, EDGES, "kosmeo", exact_below=3, detail="fast")
    assert routed["drawn_as"] == "classic" and routed["chosen"]["engine"] == "force"
    coarse = kosmeo.layout(4, EDGES, "kosmeo", exact_below=3)
    assert coarse["drawn_as"] == "kosmeo" and coarse["chosen"]["engine"] == "force"
    kept = kosmeo.layout(4, EDGES, "kosmeo", exact_below=3, detail="full")
    assert kept["drawn_as"] == "kosmeo" and kept["chosen"]["engine"] == "energy"
    springs = kosmeo.layout(4, EDGES, "springs", exact_below=3)
    assert springs["drawn_as"] == "classic" and springs["chosen"]["engine"] == "force"
    ring = kosmeo.layout(4, EDGES, "circle", circle_start="greedy")
    assert ring["chosen"]["circle"] == {"start": "greedy", "lift": False}
    lifted = kosmeo.layout(4, EDGES, "circle", circle_lift=True)
    assert lifted["chosen"]["circle"]["lift"] is True
    with pytest.raises(ValueError, match="leaf_stacking"):
        kosmeo.layout(4, EDGES, "tree", leaf_stacking="sometimes")
    # 2.5D lays out the visible part alone: its old relayout and score options are gone
    for gone in ("hide_relayout", "hide_score_budget"):
        with pytest.raises(TypeError, match=gone):
            kosmeo.layout(4, EDGES, "classic", **{gone: 1})


def test_clear_overlaps_clears_what_is_reported_without_it():
    def overlapping(**options):
        missed = kosmeo.layout(4, EDGES, "tree", size=[50.0] * 4, **options)["missed"]
        return "NodeOverlap" in dict(missed)

    assert overlapping() and overlapping(clear_overlaps=False)
    assert not overlapping(clear_overlaps=True)


def test_focus_and_grouped_report_what_they_chose_and_are_built_from_1000_nodes():
    focus = kosmeo.layout(4, EDGES, "focus", steps_per_node=30, exact_below=3)
    assert focus["drawn_as"] == "focus" and focus["chosen"]["engine"] == "energy"
    assert focus["chosen"]["focus"] == {"node": 2, "rings": 1}
    assert focus["chosen"]["grouped"] is None
    grouped = kosmeo.layout(4, EDGES, "grouped", steps_per_node=30, group=[19, 19, 3, 3])
    assert grouped["chosen"]["grouped"] == {"source": "group", "groups": 2}
    assert len(grouped["group_bounds"]) == 8 and grouped["chosen"]["focus"] is None
    ring = [(v, (v + 1) % 1000) for v in range(1000)]
    for preset in ("focus", "grouped"):
        built = kosmeo.layout(1000, ring, preset)
        assert built["drawn_as"] == preset and "from 1,000 nodes" in built["drawn_reason"]
    # In 3D they are drawn by their 3D forms
    assert kosmeo.layout(4, EDGES, "focus", dimensions=3)["drawn_as"] == "orbit"
    assert kosmeo.layout(4, EDGES, "grouped", dimensions=3)["drawn_as"] == "islands"


def test_layout_name_maps_between_the_2d_and_3d_names():
    assert kosmeo.layout_name("tree", 3) == "cone"
    assert kosmeo.layout_name("cone", 2) == "tree"
    assert kosmeo.layout_name("kosmeo", 3) == "kosmeo"
    with pytest.raises(ValueError, match="dimensions"):
        kosmeo.layout_name("tree", 4)


def coded(raised):
    """The `code` and `detail` kosmeo sets on the exceptions it raises."""
    attributes = vars(raised.value)
    return attributes["code"], attributes["detail"]


def test_errors_carry_a_code_and_their_values():
    ring = [(v, (v + 1) % 1000) for v in range(1000)]
    with pytest.raises(ValueError) as too_large:
        kosmeo.layout(1000, ring, "springs", detail="full")
    assert coded(too_large) == ("TooLarge", {"layout": "springs", "limit": 999, "node_count": 1000})
    with pytest.raises(NotImplementedError) as unsupported:
        kosmeo.layout(4, EDGES, "stress", dimensions=3, frame=(300, 200))
    assert coded(unsupported) == ("Unsupported", {"option": "frame", "layout": "stress"})
    with pytest.raises(ValueError) as unknown:
        kosmeo.layout(4, EDGES, "tree", leaf_stacking="sometimes")
    assert coded(unknown) == ("UnknownName", {"option": "leaf_stacking", "name": "sometimes"})
    with pytest.raises(ValueError) as invalid:
        kosmeo.layout(4, EDGES, "tree", leaf_stacking=3)
    assert coded(invalid) == ("InvalidOption", {"option": "leaf_stacking"})
    with pytest.raises(ValueError, match="use kosmeo with compactness 1") as removed:
        kosmeo.layout(4, EDGES, "tight")
    assert coded(removed) == ("UnknownPreset", {"name": "tight"})
    with pytest.raises(ValueError) as nosuch:
        kosmeo.layout(4, EDGES, "nosuch")
    # the whole list, every name in order
    assert str(nosuch.value).endswith(
        'unknown preset "nosuch"; the names are classic, kosmeo, stress, multilevel, springs, focus, layered, tree, radial, balloon, grouped, circle, and in 3D orbit, stack, cone, onion, bubble, islands, ball'
    )
    for name in ("spectral", "compact", "smooth"):
        with pytest.raises(ValueError, match=f"recipes/{name}.json"):
            kosmeo.layout(4, EDGES, name)
    with pytest.raises(ValueError) as out_of_range:
        kosmeo.layout(4, EDGES, "focus", main_node=19)
    code, detail = coded(out_of_range)
    assert (code, detail["option"]) == ("OptionOutOfRange", "main_node")


@pytest.mark.parametrize("dimensions", [2, 3])
@pytest.mark.parametrize(
    "preset",
    [
        "classic",
        "kosmeo",
        "stress",
        "multilevel",
        "springs",
        "focus",
        "layered",
        "tree",
        "radial",
        "balloon",
        "grouped",
        "circle",
    ],
)
def test_a_node_count_no_memory_holds_is_refused(preset, dimensions):
    with pytest.raises(ValueError) as too_large:
        kosmeo.layout(2**32 - 1, EDGES, preset, dimensions=dimensions)
    code, detail = coded(too_large)
    assert (code, detail["node_count"]) == ("TooLarge", 2**32 - 1)


def test_crossing_work_is_reported_by_the_counting_runs_only():
    # The work per move of an "auto" energy run that counts crossings in 2D
    counted = kosmeo.layout(4, EDGES, "kosmeo")["chosen"]
    assert isinstance(counted["crossing_work"], int) and counted["crossing_work"] >= 0
    assert "crossing_work" not in kosmeo.layout(4, EDGES, "classic")["chosen"]


def test_tuning_and_restarts_are_echoed_only_when_set():
    plain = kosmeo.layout(4, EDGES, "classic")
    assert "tuning" not in plain["chosen"] and "restarts" not in plain["chosen"]
    tuned = kosmeo.layout(4, EDGES, "classic", tuning={"drag_hops": 2, "place_reach": 2.0})
    assert tuned["chosen"]["tuning"] == {"drag_hops": 2}
    assert tuned["positions"] == plain["positions"]
    with pytest.raises(ValueError) as off_range:
        kosmeo.layout(4, EDGES, "classic", tuning={"drag_hops": 0})
    assert coded(off_range)[0] == "OptionOutOfRange"
    assert coded(off_range)[1]["option"] == "drag_hops"
    with pytest.raises(ValueError) as unknown:
        kosmeo.layout(4, EDGES, "classic", tuning={"nope": 1})
    # the unknown key is named, not only its value
    assert coded(unknown)[1]["option"] == "nope"
    assert "`nope`" in str(unknown.value)
    # only the exact snake_case of a key: a doubled underscore is unknown, not drag_hops
    with pytest.raises(ValueError) as doubled:
        kosmeo.layout(4, EDGES, "classic", tuning={"drag__hops": 2})
    assert coded(doubled) == (
        "OptionOutOfRange",
        {"option": "drag__hops", "value": 2.0, "range": "a key of the tuning table"},
    )
    # the table's own camelCase name is no Python name either
    with pytest.raises(ValueError) as camel:
        kosmeo.layout(4, EDGES, "classic", tuning={"dragHops": 2})
    assert coded(camel) == (
        "OptionOutOfRange",
        {"option": "dragHops", "value": 2.0, "range": "a key of the tuning table"},
    )
    # a bool is no number, as for gravity and budget
    with pytest.raises(ValueError) as flag:
        kosmeo.layout(4, EDGES, "classic", tuning={"place_reach": True})
    assert coded(flag) == ("InvalidOption", {"option": "place_reach"})
    ring = [(v, (v + 1) % 30) for v in range(30)]
    kept = kosmeo.layout(30, ring, "kosmeo", restarts=2, steps_per_node=20)
    assert kept["chosen"]["restarts"]["runs"] == 2
    # a negative count is refused with its range, not as an uncoded conversion
    with pytest.raises(ValueError) as negative:
        kosmeo.layout(30, ring, "kosmeo", restarts=-1)
    assert coded(negative) == (
        "OptionOutOfRange",
        {"option": "restarts", "value": -1.0, "range": "a whole number from 1 to 100"},
    )
    with pytest.raises(NotImplementedError) as refused:
        kosmeo.layout(4, EDGES, "classic", restarts=2)
    assert coded(refused) == ("Unsupported", {"option": "restarts", "layout": "classic"})


def test_on_progress_reports_a_climbing_fraction_that_ends_at_1():
    seen = []
    plain = kosmeo.layout(4, EDGES, "kosmeo", steps_per_node=3000)
    out = kosmeo.layout(4, EDGES, "kosmeo", steps_per_node=3000, on_progress=seen.append)
    assert out["positions"] == plain["positions"]
    assert len(seen) > 1 and seen == sorted(seen) and seen[-1] == 1.0
    assert all(0.0 <= f < 1.0 for f in seen[:-1])


def test_grouped_reports_each_nodes_group_and_focus_takes_its_main_node_and_weights():
    grouped = kosmeo.layout(4, EDGES, "grouped", steps_per_node=30, group=[19, 19, 3, 3])
    assert grouped["group"] == [1, 1, 0, 0]
    assert kosmeo.layout(4, EDGES, "tree")["group"] is None
    focus = kosmeo.layout(4, EDGES, "focus", steps_per_node=30, main_node=3)
    assert focus["chosen"]["focus"]["node"] == 3
    weighted = kosmeo.layout(4, EDGES, "focus", steps_per_node=30, ring_weight=0.0)
    assert weighted["positions"] != kosmeo.layout(4, EDGES, "focus", steps_per_node=30)["positions"]
    with pytest.raises(ValueError, match="group_weight"):
        kosmeo.layout(4, EDGES, "grouped", group_weight=-1.0)


def test_trivial_graphs_are_laid_out_at_once():
    for preset in ("kosmeo", "classic", "multilevel", "focus", "grouped", "tree", "circle"):
        assert kosmeo.layout(1, [], preset)["positions"] == [[0.0, 0.0]]
        assert kosmeo.layout(0, [], preset)["positions"] == []
        assert len(kosmeo.layout(19, [], preset)["positions"]) == 19


def test_budget_is_auto_or_a_positive_int_and_the_result_reports_the_work():
    ring = [(v, (v + 1) % 400) for v in range(400)] + [(v, (v * 7 + 3) % 400) for v in range(400)]
    auto = kosmeo.layout(400, ring, "classic", measures=False)["chosen"]["budget"]
    assert set(auto) == {"units", "planned", "auto", "cut"}
    assert auto["auto"] is True and auto["cut"] is False and auto["units"] > 0
    cut = kosmeo.layout(400, ring, "classic", budget=50_000, measures=False)["chosen"]["budget"]
    assert cut["cut"] is True and cut["auto"] is False and cut["units"] < auto["units"]
    assert kosmeo.layout(4, EDGES, "tree", budget="auto")["chosen"]["budget"] is None
    with pytest.raises(NotImplementedError) as unsupported:
        kosmeo.layout(4, EDGES, "tree", budget=100)
    assert coded(unsupported) == ("Unsupported", {"option": "budget", "layout": "tree"})
    for value in [0, -3, 1.5, float("nan"), float("inf")]:
        with pytest.raises(ValueError) as refused:
            kosmeo.layout(4, EDGES, "classic", budget=value)
        assert (coded(refused)[0], coded(refused)[1]["option"]) == ("OptionOutOfRange", "budget"), (
            value
        )
    for value in ["soon", True, [100]]:
        with pytest.raises(ValueError) as refused:
            kosmeo.layout(4, EDGES, "classic", budget=value)
        assert coded(refused) == ("InvalidOption", {"option": "budget"}), value


def test_place_new_keeps_the_placed_nodes_still_and_is_reported():
    ring = [(v, (v + 1) % 30) for v in range(30)]
    first = kosmeo.layout(30, ring, "classic")["positions"]
    grown = ring + [(0, v) for v in range(30, 36)]
    previous = [tuple(q) for q in first] + [(float("nan"), float("nan"))] * 6
    out = kosmeo.layout(36, grown, "classic", previous=previous, anchor=0, place="new")
    assert out["positions"][:30] == first
    assert out["chosen"]["place"] == "new"
    assert kosmeo.layout(30, ring, "classic")["chosen"]["place"] == "all"
    with pytest.raises(NotImplementedError) as off_classic:
        kosmeo.layout(36, grown, "tree", previous=previous, place="new")
    assert coded(off_classic) == ("Unsupported", {"option": "place", "layout": "tree"})
    with pytest.raises(ValueError) as without:
        kosmeo.layout(36, grown, "classic", place="new")
    assert (coded(without)[0], coded(without)[1]["option"]) == ("OptionOutOfRange", "place")
    with pytest.raises(ValueError) as unknown:
        kosmeo.layout(36, grown, "classic", previous=previous, place="every")
    assert coded(unknown) == ("UnknownName", {"option": "place", "name": "every"})


def test_pins_hold_on_stress_and_multilevel():
    ring = [(v, (v + 1) % 30) for v in range(30)]
    pinned = [v % 3 == 0 for v in range(30)]
    # In the plane: `previous` takes (x, y) pairs here
    for preset in ["stress", "multilevel"]:
        cold = kosmeo.layout(30, ring, preset)["positions"]
        # Doubled: exact in f32, so a pinned node can come back equal
        previous = [tuple(2.0 * x for x in q) for q in cold]
        positions = kosmeo.layout(30, ring, preset, previous=previous, pinned=pinned)["positions"]
        assert all(tuple(positions[v]) == previous[v] for v in range(30) if pinned[v]), preset
        assert any(tuple(positions[v]) != previous[v] for v in range(30) if not pinned[v]), preset
    with pytest.raises(NotImplementedError) as refused:
        kosmeo.layout(30, ring, "stress", previous=previous, pinned=pinned, dials={"node": 1.0})
    assert coded(refused) == ("Unsupported", {"option": "previous", "layout": "stress"})


def test_place_new_with_hide_keeps_the_hidden_nodes():
    ring = [(v, (v + 1) % 30) for v in range(30)]
    typed = {"types": ["A", "B"], "hide": {"node": "B"}}
    first = kosmeo.layout(30, ring, "classic", node_types=[v % 3 // 2 for v in range(30)], **typed)
    grown = ring + [(0, v) for v in range(30, 36)]
    previous = [tuple(q) for q in first["positions"]] + [(float("nan"), float("nan"))] * 6
    out = kosmeo.layout(
        36,
        grown,
        "classic",
        previous=previous,
        anchor=0,
        place="new",
        node_types=[v % 3 // 2 for v in range(30)] + [0, 1] * 3,
        **typed,
    )
    assert out["positions"][:30] == first["positions"]
    assert out["chosen"]["place"] == "new"
    assert out["chosen"]["hide"] == {
        "reason": "hide: new nodes placed, the others kept (place: new)"
    }
    assert out["hidden"]["type"] == "B"


def test_edge_lengths_and_their_refusals():
    path = [(v, v + 1) for v in range(19)]
    long = [3.0 if v % 2 else 1.0 for v in range(19)]
    plain = kosmeo.layout(20, path, "stress", size=[2.0] * 20)
    for lengths in [None, [1.0] * 19, [7.0] * 19]:
        out = kosmeo.layout(20, path, "stress", size=[2.0] * 20, edge_lengths=lengths)
        assert out["positions"] == plain["positions"], "equal lengths are the layout without them"
    for preset in ["stress", "kosmeo", "springs"]:
        at = kosmeo.layout(20, path, preset, size=[2.0] * 20, edge_lengths=long)["positions"]
        drawn = [math.dist(at[a], at[b]) for a, b in path]
        assert 1.5 < (sum(drawn[1::2]) / 9) / (sum(drawn[0::2]) / 10) < 4.5, preset
    ring = [(v, (v + 1) % 400) for v in range(400)]
    out = kosmeo.layout(400, ring, "kosmeo", edge_lengths=[1.0, 2.0] * 200)
    assert out["chosen"]["engine"] == "energy"
    assert "edge lengths" in out["drawn_reason"]
    with pytest.raises(NotImplementedError) as refused:
        kosmeo.layout(4, EDGES, "classic", edge_lengths=[1.0] * 4)
    assert coded(refused) == ("Unsupported", {"option": "edge_lengths", "layout": "classic"})
    for lengths, code, detail in [
        ([1.0] * 3, "LengthMismatch", {"what": "edge_lengths"}),
        ([1.0, 0.0, 1.0, 1.0], "OptionOutOfRange", {"option": "edge_lengths", "value": 0.0}),
        ([1.0, 2000.0, 1.0, 1.0], "OptionOutOfRange", {"option": "edge_lengths", "value": 2000.0}),
    ]:
        with pytest.raises(ValueError) as refused:
            kosmeo.layout(4, EDGES, "stress", edge_lengths=lengths)
        got = coded(refused)
        assert (got[0], {key: got[1][key] for key in detail}) == (code, detail)


def test_classic_force_options_and_their_refusals():
    ring = [(v, (v + 1) % 40) for v in range(40)] + [(0, 20), (5, 25)]
    plain = kosmeo.layout(40, ring, "classic")
    assert plain["chosen"]["gravity"] == {"value": 0.05, "auto": True}
    ones = kosmeo.layout(40, ring, "classic", edge_weights=[1.0] * len(ring))
    assert ones["positions"] == plain["positions"], "all weights 1 is the unweighted layout"
    for option, value in [
        ("edge_weights", [3.0] + [1.0] * (len(ring) - 1)),
        ("hubs", "outside"),
        ("cluster_separation", 1.0),
        ("gravity", 0.5),
        ("gravity_grows", False),
        ("theta", 0.5),
    ]:
        out = kosmeo.layout(40, ring, "classic", **{option: value})
        assert out["positions"] != plain["positions"], option
    assert kosmeo.layout(40, ring, "classic", gravity=0.5)["chosen"]["gravity"] == {
        "value": 0.5,
        "auto": False,
    }
    assert kosmeo.layout(4, EDGES, "tree")["chosen"]["gravity"] is None
    with pytest.raises(NotImplementedError) as off_classic:
        kosmeo.layout(4, EDGES, "kosmeo", edge_weights=[1.0] * 4)
    assert coded(off_classic) == ("Unsupported", {"option": "edge_weights", "layout": "kosmeo"})
    for option, value in [
        ("edge_weights", [1.0, -1.0, 1.0, 1.0]),
        ("cluster_separation", 2.0),
        ("gravity", -1.0),
        ("edge_weight_power", float("nan")),
        ("pack", float("inf")),
        ("theta", -0.5),
    ]:
        with pytest.raises(ValueError) as refused:
            kosmeo.layout(4, EDGES, "classic", **{option: value})
        expected = option
        assert (coded(refused)[0], coded(refused)[1]["option"]) == ("OptionOutOfRange", expected), (
            option
        )
    with pytest.raises(ValueError) as unknown:
        kosmeo.layout(4, EDGES, "classic", hubs="middle")
    assert coded(unknown) == ("UnknownName", {"option": "hubs", "name": "middle"})
    for value in ["strong", True]:
        with pytest.raises(ValueError) as invalid:
            kosmeo.layout(4, EDGES, "classic", gravity=value)
        assert coded(invalid) == ("InvalidOption", {"option": "gravity"}), value


def test_edges_captions_and_start_take_any_pairs():
    # Edges loaded from JSON arrive as lists of lists; numpy rows and tuples give the same layout
    tuples = kosmeo.layout(4, EDGES, "classic", captions=[(30.0, 12.0)] * 4)
    lists = kosmeo.layout(4, [list(e) for e in EDGES], "classic", captions=[[30.0, 12.0]] * 4)
    assert lists["positions"] == tuples["positions"]
    started = kosmeo.layout(
        4, EDGES, "stress", start=[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    )
    assert len(started["positions"]) == 4
    np = pytest.importorskip("numpy")
    rows = kosmeo.layout(4, np.array(EDGES), "classic", captions=np.array([[30.0, 12.0]] * 4))
    assert rows["positions"] == tuples["positions"]


def test_previous_start_and_frame_take_any_sequences_of_the_layouts_dimensions():
    ring = [(v, (v + 1) % 30) for v in range(30)]
    pinned = [v % 3 == 0 for v in range(30)]
    # 3D pins on stress: lists of triples, kept to the bit (doubled, so exact in f32)
    cold = kosmeo.layout(30, ring, "stress", dimensions=3)["positions"]
    previous = [[2.0 * x for x in q] for q in cold]
    positions = kosmeo.layout(30, ring, "stress", dimensions=3, previous=previous, pinned=pinned)[
        "positions"
    ]
    assert all(list(positions[v]) == previous[v] for v in range(30) if pinned[v])
    assert any(list(positions[v]) != previous[v] for v in range(30) if not pinned[v])
    # A result's positions pass back as previous as they come, in 2D and 3D
    np = pytest.importorskip("numpy")
    for dimensions in (2, 3):
        first = kosmeo.layout(30, ring, "stress", dimensions=dimensions)["positions"]
        for given in (first, np.array(first)):
            again = kosmeo.layout(
                30, ring, "stress", dimensions=dimensions, previous=given, pinned=[True] * 30
            )
            assert again["positions"] == first, dimensions
    corners = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 1]]
    started = kosmeo.layout(4, EDGES, "multilevel", dimensions=3, start=corners)
    assert [len(p) for p in started["positions"]] == [3] * 4
    framed = kosmeo.layout(4, EDGES, "kosmeo", frame=(800, 600))
    assert kosmeo.layout(4, EDGES, "kosmeo", frame=[800, 600])["positions"] == framed["positions"]
    # Points of the wrong width, or the wrong number of them, are refused with a code
    with pytest.raises(ValueError) as pairs_in_3d:
        kosmeo.layout(30, ring, "stress", dimensions=3, previous=[(0.0, 0.0)] * 30, pinned=pinned)
    assert coded(pairs_in_3d) == ("InvalidOption", {"option": "previous"})
    with pytest.raises(ValueError) as triples_in_2d:
        kosmeo.layout(4, EDGES, "stress", start=[(0.0, 0.0, 0.0)] * 4)
    assert coded(triples_in_2d) == ("InvalidOption", {"option": "start"})
    with pytest.raises(ValueError) as too_few:
        kosmeo.layout(30, ring, "stress", dimensions=3, previous=first[:29], pinned=pinned)
    code, detail = coded(too_few)
    assert (code, detail["what"]) == ("LengthMismatch", "previous")


def test_sizes_and_captions_that_are_negative_or_not_finite_are_refused():
    # A NaN size panicked the engine before 0.4.1
    for bad in (float("nan"), float("inf"), -1.0):
        with pytest.raises(ValueError) as sized:
            kosmeo.layout(3, [(0, 1)], size=[bad, 1, 1])
        code, detail = coded(sized)
        assert (code, detail["option"]) == ("OptionOutOfRange", "size"), bad
        with pytest.raises(ValueError) as captioned:
            kosmeo.layout(3, [(0, 1)], "stress", captions=[(0, 0), (4, bad), (0, 0)])
        code, detail = coded(captioned)
        assert (code, detail["option"]) == ("OptionOutOfRange", "caption"), bad


def test_an_edge_of_three_values_is_refused():
    with pytest.raises(ValueError) as raised:
        kosmeo.layout(3, [[0, 1, 2]], "classic")
    assert coded(raised) == ("InvalidOption", {"option": "edges"})


def test_an_item_that_is_not_a_pair_is_refused():
    for option, edges, given in [
        ("edges", [0], {}),
        ("edges", [(0, -1)], {}),
        ("edges", [(0, "x")], {}),
        ("captions", [(0, 1)], {"captions": [1.0] * 3}),
        ("start", [(0, 1)], {"start": [0.0, 1.0, 2.0]}),
    ]:
        with pytest.raises(ValueError) as raised:
            kosmeo.layout(3, edges, "classic", **given)
        assert coded(raised) == ("InvalidOption", {"option": option})


def test_an_unknown_start_is_an_unknown_name():
    with pytest.raises(ValueError) as raised:
        kosmeo.layout(3, [(0, 1)], "classic", start="random")
    assert coded(raised) == ("UnknownName", {"option": "start", "name": "random"})


def test_chosen_goals_and_preset_dials():
    ring = [(v, (v + 1) % 30) for v in range(30)]
    goals = kosmeo.layout(
        30, ring, "kosmeo", dials={"cross": 0.8, "stress": 0.0}, exact_below=10, detail="fast"
    )["chosen"]["goals"]
    # Routed to classic: crossings go unapplied, a goal switched off counts as honoured
    assert goals == {"honoured": ["stress"], "fixed": [], "ignored": ["cross"]}
    assert kosmeo.layout(30, ring, "tree")["chosen"]["goals"] == {
        "honoured": [],
        "fixed": [],
        "ignored": [],
    }
    dials = kosmeo.preset_dials("kosmeo")
    assert [d["goal"] for d in dials][-1] == "compactness" and len(dials) == 18
    assert all(
        d["value"] is not None and d["status"] == "honoured" for d in dials if d["goal"] == "cross"
    )
    assert {d["goal"]: d["status"] for d in kosmeo.preset_dials("cone")}["node"] == "fixed"
    assert {d["goal"]: d["status"] for d in kosmeo.preset_dials("stress", dimensions=3)}[
        "cross"
    ] == "ignored"
    with pytest.raises(ValueError):
        kosmeo.preset_dials("nope")


def test_engine_picks_a_neutral_preset_and_must_own_the_preset():
    ring = [(v, (v + 1) % 12) for v in range(12)]
    for engine, preset in [("energy", "kosmeo"), ("force", "classic"), ("layered", "layered")]:
        out = kosmeo.layout(12, ring, engine=engine, steps_per_node=5)
        assert (out["drawn_as"], out["chosen"]["engine"]) == (preset, engine)
    assert kosmeo.layout(12, ring, "circle", engine="layered")["drawn_as"] == "circle"
    with pytest.raises(ValueError) as mismatch:
        kosmeo.layout(12, ring, "kosmeo", engine="force")
    assert coded(mismatch) == ("InvalidOption", {"option": "engine"})
    with pytest.raises(ValueError) as unknown:
        kosmeo.layout(12, ring, engine="multilevel")
    assert coded(unknown) == ("UnknownName", {"option": "engine", "name": "multilevel"})


def test_a_tree_past_four_to_one_is_banded_and_says_why():
    broom = [(0, k) for k in range(1, 11)] + [
        (k, 11 + 3 * (k - 1) + j) for k in range(1, 11) for j in range(3)
    ]
    banded = kosmeo.layout(41, broom, "tree", leaf_stacking=False)["chosen"]["subtree_rows"]
    assert banded["reason"] == "wide" and banded["band_width"] > 0
    assert (
        kosmeo.layout(41, broom, "tree", leaf_stacking=False, subtree_rows=False)["chosen"][
            "subtree_rows"
        ]
        is None
    )


RECIPES = sorted((Path(__file__).parents[4] / "recipes").glob("*.json"))


@pytest.mark.parametrize("path", RECIPES, ids=lambda p: p.stem)
def test_a_recipes_options_pass_in_snake_case(path):
    recipe = json.loads(path.read_text(encoding="utf-8"))
    options = {re.sub(r"(?<!^)(?=[A-Z])", "_", k).lower(): v for k, v in recipe["options"].items()}
    out = kosmeo.layout(4, EDGES, recipe["preset"], **options)
    assert len(out["positions"]) == 4


def test_the_recipes_are_found():
    assert len(RECIPES) >= 17


def test_the_energy_start_is_reported_and_auto_picks_by_size():
    ring = [(v, (v + 1) % 40) for v in range(40)] + [(0, 20), (5, 25)]
    small = kosmeo.layout(40, ring, "kosmeo")["chosen"]["start"]
    assert small == {"name": "planar", "area": "one", "reason": "size"}
    big = [(v, (v + 1) % 60) for v in range(60)] + [(0, 30), (7, 40)]
    assert kosmeo.layout(60, big, "kosmeo", start="auto")["chosen"]["start"] == {
        "name": "classic",
        "area": "floor",
        "reason": "size",
    }
    pinned = kosmeo.layout(40, ring, "kosmeo", start="pivot")["chosen"]["start"]
    assert pinned == {"name": "pivot", "area": "schedule", "reason": None}
    assert kosmeo.layout(4, EDGES, "tree")["chosen"]["start"] is None
    assert kosmeo.layout(4, EDGES, "tree")["chosen"]["stopped"] is None
    fast = kosmeo.layout(40, ring, "kosmeo", detail="fast", exact_below=10)
    assert fast["chosen"]["engine"] == "force"


def test_device_is_the_cpu_here():
    ring = [(v, (v + 1) % 30) for v in range(30)]
    for device, reason in [(None, "unsupported"), ("auto", "unsupported"), ("cpu", "asked")]:
        chosen = kosmeo.layout(30, ring, "classic", device=device)["chosen"]
        assert (chosen["device"], chosen["device_reason"]) == ("cpu", reason)
    with pytest.raises(NotImplementedError) as refused:
        kosmeo.layout(30, ring, "classic", device="gpu")
    assert coded(refused) == ("Unsupported", {"option": "device", "layout": "classic"})
    with pytest.raises(ValueError) as unknown:
        kosmeo.layout(30, ring, "classic", device="tpu")
    assert coded(unknown) == ("UnknownName", {"option": "device", "name": "tpu"})
