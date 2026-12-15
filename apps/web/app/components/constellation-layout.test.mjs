import assert from "node:assert/strict";
import test from "node:test";
import { buildMapGroups } from "./constellation-layout.ts";

function syntheticGroups() {
  const groups = [];
  let sequence = 0;
  for (const department of ["Science", "Arts"]) {
    for (const location of ["Lab A", "Lab B", "Library"]) {
      const nodes = Array.from({ length: 20 }, (_, index) => {
        sequence += 1;
        const id = "synthetic-" + String(sequence).padStart(3, "0");
        return {
          id,
          name: id,
          hostname: "host-" + String(sequence).padStart(3, "0"),
          asset_code: "SAI-" + String(sequence).padStart(3, "0"),
        };
      });
      groups.push({ department, location, nodes });
    }
  }
  return groups;
}

test("groups 120 devices by department, location, and department-location segment", () => {
  const source = syntheticGroups();

  const departments = buildMapGroups(source, "department");
  assert.equal(departments.length, 2);
  assert.deepEqual(departments.map((group) => group.label), ["Arts", "Science"]);
  assert.deepEqual(departments.map((group) => group.nodes.length), [60, 60]);
  assert.equal(departments[0].sublabel, "3 locations");

  const locations = buildMapGroups(source, "location");
  assert.equal(locations.length, 3);
  assert.deepEqual(locations.map((group) => group.label), ["Lab A", "Lab B", "Library"]);
  assert.deepEqual(locations.map((group) => group.nodes.length), [40, 40, 40]);
  assert.equal(locations[0].sublabel, "Arts · Science");

  const segments = buildMapGroups(source, "segment");
  assert.equal(segments.length, 6);
  assert.ok(segments.every((group) => group.nodes.length === 20));
  assert.equal(segments[0].key, "Arts::Lab A");
  assert.equal(segments[0].sublabel, "Arts");

  const flattened = segments.flatMap((group) => group.nodes);
  assert.equal(new Set(flattened.map((node) => node.id)).size, 120);
  assert.equal(flattened.length, 120);
});

test("sorts nodes by display name without mutating source observations", () => {
  const source = [{
    department: "Science",
    location: "Lab A",
    nodes: [
      { id: "b", name: "B", hostname: "host-b" },
      { id: "a", name: "A", hostname: "host-a" },
    ],
  }];

  const result = buildMapGroups(source, "segment");
  assert.deepEqual(result[0].nodes.map((node) => node.id), ["a", "b"]);
  assert.equal("department" in source[0].nodes[0], false);
});

test("returns no groups for an empty inventory projection", () => {
  assert.deepEqual(buildMapGroups([], "department"), []);
});
