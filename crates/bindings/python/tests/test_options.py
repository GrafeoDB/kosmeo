"""The 0.1.0 option surface: hide, types, groups, dimensions and the extra result fields."""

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


def test_hide_names_are_checked():
    with pytest.raises(ValueError, match="no type named"):
        kosmeo.layout(4, EDGES, "classic", types=["Person"], hide={"node": "Place"})
    with pytest.raises(ValueError, match="hide is"):
        kosmeo.layout(4, EDGES, "classic", hide="sometimes")


def test_groups_and_dimensions_are_checked():
    with pytest.raises(ValueError, match="group"):
        kosmeo.layout(4, EDGES, "classic", group=[0, 1])
    with pytest.raises(ValueError, match="dimensions"):
        kosmeo.layout(4, EDGES, "classic", dimensions=4)


def test_the_result_names_the_preset_that_drew_it():
    out = kosmeo.layout(4, EDGES, "tree")
    assert (out["drawn_as"], out["drawn_reason"]) == ("tree", "")
    ring = [(v, (v + 1) % 1000) for v in range(1000)]
    routed = kosmeo.layout(1000, ring, "spectral", measures=False)
    assert routed["drawn_as"] == "classic" and routed["drawn_reason"]
    assert "springs" in kosmeo.PRESETS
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
    routed = kosmeo.layout(4, EDGES, "spectral", exact_below=3)
    assert routed["drawn_as"] == "classic" and routed["chosen"]["engine"] == "multilevel"
    full = kosmeo.layout(4, EDGES, "spectral", exact_below=3, detail="full")
    assert full["chosen"]["engine"] == "energy"
    ring = kosmeo.layout(4, EDGES, "circle", circle_start="greedy")
    assert ring["chosen"]["circle"] == {"start": "greedy", "lift": False}
    lifted = kosmeo.layout(4, EDGES, "circle", circle_lift=True)
    assert lifted["chosen"]["circle"]["lift"] is True
    with pytest.raises(ValueError, match="hide_relayout"):
        kosmeo.layout(4, EDGES, "classic", hide_relayout="sometimes")
