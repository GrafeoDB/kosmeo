// One OGDF layout as a process: `ogdf_layout GRAPH OUT LAYOUT DIMENSIONS SEED`, on OGDF's defaults. It reads the
// harness's graph files and writes its raw position files, as rust/src/bin/layout.rs does.

#include <ogdf/basic/Graph.h>
#include <ogdf/basic/GraphAttributes.h>
#include <ogdf/basic/simple_graph_alg.h>
#include <ogdf/misclayout/BalloonLayout.h>
#include <ogdf/misclayout/CircularLayout.h>
#include <ogdf/tree/RadialTreeLayout.h>

#include <bit>
#include <charconv>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <iterator>
#include <stdexcept>
#include <string>
#include <vector>

namespace {

// The width of a node in every drawing: kosmeo's radius of 7
constexpr double NODE_WIDTH = 14.0;

std::string readText(const std::string& path) {
	std::ifstream file(path, std::ios::binary);
	if (!file) {
		throw std::runtime_error("can't read " + path);
	}
	return {std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()};
}

// The whole numbers after `"key":`, one or a list. The harness writes these files itself, so this is all the JSON there is
std::vector<int> numbersOf(const std::string& text, const std::string& key) {
	const std::string name = '"' + key + "\":";
	const size_t at = text.find(name);
	if (at == std::string::npos) {
		throw std::runtime_error("the graph has no " + key);
	}
	const char* next = text.data() + at + name.size();
	const char* const end = text.data() + text.size();
	const bool list = *next == '[';
	next += list;
	std::vector<int> numbers;
	int number = 0;
	while (next < end) {
		const auto [after, error] = std::from_chars(next, end, number);
		if (error != std::errc()) {
			break;
		}
		numbers.push_back(number);
		next = after;
		if (!list || *next != ',') {
			break;
		}
		++next;
	}
	return numbers;
}

void layOut(const std::string& layout, ogdf::GraphAttributes& drawing) {
	const ogdf::Graph& graph = drawing.constGraph();
	// What a release build of OGDF takes for granted
	if (layout == "balloon") {
		if (!ogdf::isConnected(graph)) {
			throw std::runtime_error("balloon needs a graph in one part");
		}
		ogdf::BalloonLayout().call(drawing);
	} else if (layout == "circular") {
		ogdf::CircularLayout().call(drawing);
	} else if (layout == "radial tree") {
		if (!ogdf::isArborescence(graph)) {
			throw std::runtime_error("radial tree needs a tree with its edges away from the root");
		}
		ogdf::RadialTreeLayout().call(drawing);
	} else {
		throw std::runtime_error("no layout named " + layout);
	}
}

void writePositions(const std::string& path, const ogdf::GraphAttributes& drawing, const std::vector<ogdf::node>& nodes) {
	static_assert(std::endian::native == std::endian::little, "position files are little-endian");
	std::vector<float> positions;
	positions.reserve(2 * nodes.size());
	for (ogdf::node v : nodes) {
		positions.push_back(static_cast<float>(drawing.x(v)));
		positions.push_back(static_cast<float>(drawing.y(v)));
	}
	std::ofstream file(path, std::ios::binary);
	file.write(reinterpret_cast<const char*>(positions.data()), static_cast<std::streamsize>(positions.size() * sizeof(float)));
	if (!file) {
		throw std::runtime_error("can't write " + path);
	}
}

} // namespace

int main(int count, char** arguments) {
	if (count != 6) {
		std::cerr << "ogdf_layout GRAPH OUT LAYOUT DIMENSIONS SEED\n";
		return EXIT_FAILURE;
	}
	try {
		if (std::string(arguments[4]) != "2") {
			throw std::runtime_error("these layouts are flat");
		}
		const std::string text = readText(arguments[1]);
		ogdf::setSeed(std::stoi(arguments[5]));
		ogdf::Graph graph;
		std::vector<ogdf::node> nodes(static_cast<size_t>(numbersOf(text, "nodes").at(0)));
		for (ogdf::node& v : nodes) {
			v = graph.newNode();
		}
		const std::vector<int> ends = numbersOf(text, "edges");
		for (size_t i = 0; i + 1 < ends.size(); i += 2) {
			graph.newEdge(nodes.at(static_cast<size_t>(ends[i])), nodes.at(static_cast<size_t>(ends[i + 1])));
		}
		ogdf::GraphAttributes drawing(graph, ogdf::GraphAttributes::nodeGraphics | ogdf::GraphAttributes::edgeGraphics);
		drawing.setAllWidth(NODE_WIDTH);
		drawing.setAllHeight(NODE_WIDTH);
		layOut(arguments[3], drawing);
		writePositions(arguments[2], drawing, nodes);
	} catch (const std::exception& error) {
		std::cerr << error.what() << '\n';
		return EXIT_FAILURE;
	}
	return EXIT_SUCCESS;
}
