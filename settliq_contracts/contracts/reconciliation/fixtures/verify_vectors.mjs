#!/usr/bin/env node
/**
 * Independent off-chain Merkle proof verifier for reconciliation fixtures.
 * Consumes `merkle_proof_vectors.v1.json` and verifies:
 *   1. Tree construction from `leaf_order` matches `expected_root`.
 *   2. Each valid and altered proof case matches `expected_valid`.
 */

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const __dirname = dirname(fileURLToPath(import.meta.url));
const fixturePath = join(__dirname, 'merkle_proof_vectors.v1.json');
const fixture = JSON.parse(readFileSync(fixturePath, 'utf8'));

const LEAF_PREFIX = Buffer.from(fixture.leaf_prefix_hex, 'hex');
const NODE_PREFIX = Buffer.from(fixture.node_prefix_hex, 'hex');

function sha256(buf) {
  return createHash('sha256').update(buf).digest();
}

function hashLeaf(paymentIdHex) {
  const payload = Buffer.from(paymentIdHex, 'hex');
  assert.equal(payload.length, 32, 'payment_id must be 32 bytes');
  return sha256(Buffer.concat([LEAF_PREFIX, payload]));
}

function hashPair(leftBuf, rightBuf) {
  assert.equal(leftBuf.length, 32, 'left node must be 32 bytes');
  assert.equal(rightBuf.length, 32, 'right node must be 32 bytes');
  return sha256(Buffer.concat([NODE_PREFIX, leftBuf, rightBuf]));
}

function computeRootFromLeaves(leafOrder) {
  let level = leafOrder.map(hashLeaf);
  while (level.length > 1) {
    const next = [];
    for (let i = 0; i < level.length; i += 2) {
      if (i + 1 < level.length) {
        next.push(hashPair(level[i], level[i + 1]));
      } else {
        next.push(level[i]);
      }
    }
    level = next;
  }
  return level[0];
}

function verifyProof(paymentIdHex, proof, expectedRootHex) {
  let current = hashLeaf(paymentIdHex);
  for (const node of proof) {
    const sibling = Buffer.from(node.sibling, 'hex');
    current = node.is_left
      ? hashPair(sibling, current)
      : hashPair(current, sibling);
  }
  return current.toString('hex') === expectedRootHex;
}

let totalCases = 0;
for (const tree of fixture.trees) {
  const computedRoot = computeRootFromLeaves(tree.leaf_order).toString('hex');
  assert.equal(
    computedRoot,
    tree.expected_root,
    `Root mismatch for tree ${tree.name}: got ${computedRoot}, expected ${tree.expected_root}`,
  );

  for (let i = 0; i < tree.leaf_order.length; i++) {
    const leafHex = hashLeaf(tree.leaf_order[i]).toString('hex');
    assert.equal(
      leafHex,
      tree.leaf_hashes[i],
      `Leaf hash mismatch at index ${i} in tree ${tree.name}`,
    );
  }

  for (const tc of tree.cases) {
    const actualValid = verifyProof(tc.payment_id, tc.proof, tree.expected_root);
    assert.equal(
      actualValid,
      tc.expected_valid,
      `Case ${tree.name}/${tc.name}: expected ${tc.expected_valid}, got ${actualValid}`,
    );
    totalCases++;
  }
}

console.log(
  `Verified ${fixture.trees.length} trees and ${totalCases} proof cases from ${fixturePath}`,
);
