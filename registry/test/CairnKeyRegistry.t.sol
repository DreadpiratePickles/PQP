// SPDX-License-Identifier: Apache-2.0 OR MIT
pragma solidity 0.8.38;

import {CairnKeyRegistry} from "../src/CairnKeyRegistry.sol";
import {TestBase, Vm} from "./TestBase.sol";

/// Unit and fuzz tests for every access path: publish, revoke, checkpoint, the
/// public constants, Ether and unknown selectors.
contract CairnKeyRegistryTest is TestBase {
    CairnKeyRegistry internal reg;

    bytes32 internal constant ENTRY_TOPIC = keccak256("EntryAppended(uint64,bytes32,uint64,bytes32,bytes,bytes32)");

    function setUp() public {
        reg = new CairnKeyRegistry();
    }

    function _sigOk(bytes memory sig) internal view returns (bool) {
        return sig.length > 0 && sig.length <= reg.MAX_SIGNATURE_BYTES();
    }

    function _checkLastEvent(uint64 index, bytes32 id, uint64 version, bytes32 hash, bytes memory sig, bytes32 head)
        internal
    {
        Vm.Log[] memory logs = vm.getRecordedLogs();
        assertEq(logs.length, 1, "one event per append");
        Vm.Log memory l = logs[0];
        assertTrue(l.emitter == address(reg), "emitter");
        assertEq(l.topics.length, 3, "topics");
        assertEq(l.topics[0], ENTRY_TOPIC, "event signature");
        assertEq(uint256(l.topics[1]), uint256(index), "indexed index");
        assertEq(l.topics[2], id, "indexed identity");
        (uint64 v, bytes32 h, bytes memory s, bytes32 hd) = abi.decode(l.data, (uint64, bytes32, bytes, bytes32));
        assertEq(uint256(v), uint256(version), "event version");
        assertEq(h, hash, "event bundle hash");
        assertEq(s, sig, "event signature bytes");
        assertEq(hd, head, "event head");
    }

    // ---- constants and the empty log ----

    function test_constants() public view {
        assertEq(reg.HEAD_LABEL(), bytes("cairn/registry/v1/head"), "head label matches the Rust client");
        assertEq(reg.MAX_SIGNATURE_BYTES(), 4096, "bound matches the Rust client");
    }

    function test_initialCheckpointIsGenesis() public view {
        (uint64 count, bytes32 head) = reg.checkpoint();
        assertEq(count, 0, "count");
        assertEq(head, bytes32(0), "genesis head");
    }

    // ---- publish ----

    function testFuzz_publishAppends(bytes32 id, uint64 version, bytes32 hash, bytes memory sig, address caller)
        public
    {
        vm.assume(version != 0 && hash != bytes32(0) && _sigOk(sig));
        (, bytes32 before) = reg.checkpoint();
        vm.recordLogs();
        vm.prank(caller);
        uint64 index = reg.publish(id, version, hash, sig);
        (uint64 count, bytes32 head) = reg.checkpoint();
        assertEq(index, 0, "first index");
        assertEq(count, 1, "count");
        assertEq(head, modelHead(before, id, version, hash, sig), "head");
        _checkLastEvent(0, id, version, hash, sig, head);
    }

    function testFuzz_publishZeroHashReverts(bytes32 id, uint64 version, bytes memory sig) public {
        vm.assume(version != 0 && _sigOk(sig));
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.ZeroBundleHash.selector));
        reg.publish(id, version, bytes32(0), sig);
        (uint64 count,) = reg.checkpoint();
        assertEq(count, 0, "nothing appended");
    }

    // ---- revoke ----

    function testFuzz_revokeAppendsTombstone(bytes32 id, uint64 version, bytes memory sig, address caller) public {
        vm.assume(version != 0 && _sigOk(sig));
        vm.recordLogs();
        vm.prank(caller);
        uint64 index = reg.revoke(id, version, sig);
        (uint64 count, bytes32 head) = reg.checkpoint();
        assertEq(index, 0, "first index");
        assertEq(count, 1, "count");
        assertEq(head, modelHead(bytes32(0), id, version, bytes32(0), sig), "head");
        _checkLastEvent(0, id, version, bytes32(0), sig, head);
    }

    // ---- refusals shared by both paths ----

    function testFuzz_zeroVersionReverts(bytes32 id, bytes32 hash, bytes memory sig) public {
        vm.assume(hash != bytes32(0) && _sigOk(sig));
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.ZeroVersion.selector));
        reg.publish(id, 0, hash, sig);
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.ZeroVersion.selector));
        reg.revoke(id, 0, sig);
        (uint64 count,) = reg.checkpoint();
        assertEq(count, 0, "nothing appended");
    }

    function testFuzz_signatureLengthBounds(bytes32 id, uint64 version, bytes32 hash, uint16 extra, uint256 seed)
        public
    {
        vm.assume(version != 0 && hash != bytes32(0));
        uint256 max = reg.MAX_SIGNATURE_BYTES();
        bytes memory empty = "";
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.BadSignatureLength.selector, uint256(0)));
        reg.publish(id, version, hash, empty);
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.BadSignatureLength.selector, uint256(0)));
        reg.revoke(id, version, empty);
        uint256 over = max + 1 + bound(extra, 0, 2048);
        bytes memory big = bytesFrom(seed, over);
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.BadSignatureLength.selector, over));
        reg.publish(id, version, hash, big);
        vm.expectRevert(abi.encodeWithSelector(CairnKeyRegistry.BadSignatureLength.selector, over));
        reg.revoke(id, version, big);
        (uint64 count,) = reg.checkpoint();
        assertEq(count, 0, "nothing appended");
        // Exactly the bound is accepted on both paths.
        reg.publish(id, version, hash, bytesFrom(seed, max));
        reg.revoke(id, version, bytesFrom(seed, 1));
        (count,) = reg.checkpoint();
        assertEq(count, 2, "bound accepted");
    }

    // ---- sequences: append-only, the head is the model's chain ----

    function testFuzz_sequenceMatchesModel(uint256 seed, uint8 steps) public {
        uint256 n = bound(steps, 1, 24);
        bytes32 head;
        for (uint256 i = 0; i < n; i++) {
            uint256 r = uint256(keccak256(abi.encode(seed, i)));
            // A small identity space, so identities repeat and versions collide.
            bytes32 id = bytes32(r % 3);
            uint64 version = uint64(bound(r >> 8, 1, 4));
            bytes memory sig = bytesFrom(r, bound(r >> 16, 1, 96));
            bytes32 hash;
            uint64 index;
            if ((r >> 32) % 4 == 0) {
                index = reg.revoke(id, version, sig);
            } else {
                hash = keccak256(abi.encode(r));
                index = reg.publish(id, version, hash, sig);
            }
            assertEq(index, i, "index is the old count");
            head = modelHead(head, id, version, hash, sig);
            (uint64 count, bytes32 h) = reg.checkpoint();
            assertEq(count, i + 1, "count");
            assertEq(h, head, "head");
        }
    }

    function testFuzz_samePayloadTwiceIsTwoEntries(bytes32 id, uint64 version, bytes32 hash, bytes memory sig) public {
        // The contract never deduplicates: a replay is a new entry, and the client
        // ignores it. The head still moves, so the log is never rewritten.
        vm.assume(version != 0 && hash != bytes32(0) && _sigOk(sig));
        reg.publish(id, version, hash, sig);
        (, bytes32 h1) = reg.checkpoint();
        reg.publish(id, version, hash, sig);
        (uint64 count, bytes32 h2) = reg.checkpoint();
        assertEq(count, 2, "count");
        assertTrue(h1 != h2, "head moves on replay");
        assertEq(h2, modelHead(h1, id, version, hash, sig), "head");
    }

    function testFuzz_checkpointIsPure(bytes32 id, uint64 version, bytes32 hash, bytes memory sig) public {
        vm.assume(version != 0 && hash != bytes32(0) && _sigOk(sig));
        reg.publish(id, version, hash, sig);
        (uint64 c1, bytes32 h1) = reg.checkpoint();
        (bool ok, bytes memory ret) = address(reg).staticcall(abi.encodeCall(CairnKeyRegistry.checkpoint, ()));
        assertTrue(ok, "checkpoint is callable as a static call");
        (uint64 c2, bytes32 h2) = abi.decode(ret, (uint64, bytes32));
        assertEq(c1, c2, "count stable");
        assertEq(h1, h2, "head stable");
    }

    // ---- Ether and unknown calls ----

    function testFuzz_rejectsEther(uint256 amount, bytes memory data) public {
        amount = bound(amount, 1, 1e30);
        vm.deal(address(this), amount);
        (bool ok,) = address(reg).call{value: amount}(data);
        assertTrue(!ok, "no call accepts Ether");
        (bool ok2,) = address(reg).call{value: amount}(
            abi.encodeCall(CairnKeyRegistry.publish, (bytes32(0), 1, bytes32(uint256(1)), hex"01"))
        );
        assertTrue(!ok2, "publish is not payable");
        assertEq(address(reg).balance, 0, "holds no Ether");
    }

    function testFuzz_unknownSelectorReverts(bytes4 selector, bytes memory rest) public {
        vm.assume(
            selector != CairnKeyRegistry.publish.selector && selector != CairnKeyRegistry.revoke.selector
                && selector != CairnKeyRegistry.checkpoint.selector && selector != reg.HEAD_LABEL.selector
                && selector != reg.MAX_SIGNATURE_BYTES.selector
        );
        (bool ok,) = address(reg).call(abi.encodePacked(selector, rest));
        assertTrue(!ok, "no fallback");
        (uint64 count,) = reg.checkpoint();
        assertEq(count, 0, "nothing appended");
    }

    function test_malformedCalldataReverts() public {
        // A publish whose signature offset points past the calldata.
        (bool ok,) = address(reg)
            .call(
                abi.encodePacked(
                    CairnKeyRegistry.publish.selector,
                    bytes32(uint256(1)),
                    bytes32(uint256(1)),
                    bytes32(uint256(1)),
                    bytes32(uint256(0xffff))
                )
            );
        assertTrue(!ok, "bad offset refused");
        (uint64 count,) = reg.checkpoint();
        assertEq(count, 0, "nothing appended");
    }
}
