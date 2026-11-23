// SPDX-License-Identifier: Apache-2.0 OR MIT
pragma solidity 0.8.38;

import {CairnKeyRegistry} from "../src/CairnKeyRegistry.sol";
import {TestBase} from "./TestBase.sol";

/// Drives the registry with random publish and revoke calls (valid and invalid) and
/// keeps an independent model of the log.
contract Handler is TestBase {
    CairnKeyRegistry public reg;
    uint64 public appended;
    bytes32 public modelHeadValue;
    uint256 public reverted;

    constructor(CairnKeyRegistry r) {
        reg = r;
    }

    function _sig(uint256 seed, uint256 lenSeed) internal view returns (bytes memory) {
        // Mostly valid lengths, sometimes 0 or over the bound.
        uint256 max = reg.MAX_SIGNATURE_BYTES();
        uint256 len = bound(lenSeed, 0, max + 8);
        if (len > 200 && len <= max) len = bound(lenSeed, 1, 200);
        return bytesFrom(seed, len);
    }

    function publish(uint8 idSeed, uint64 version, bytes32 hash, uint256 seed, uint256 lenSeed) external {
        bytes32 id = bytes32(uint256(idSeed % 4));
        version = uint64(bound(version, 0, 5));
        bytes memory sig = _sig(seed, lenSeed);
        try reg.publish(id, version, hash, sig) returns (uint64 index) {
            require(index == appended, "index");
            appended += 1;
            modelHeadValue = modelHead(modelHeadValue, id, version, hash, sig);
        } catch {
            require(version == 0 || hash == bytes32(0) || sig.length == 0 || sig.length > 4096, "spurious revert");
            reverted += 1;
        }
    }

    function revoke(uint8 idSeed, uint64 version, uint256 seed, uint256 lenSeed) external {
        bytes32 id = bytes32(uint256(idSeed % 4));
        version = uint64(bound(version, 0, 5));
        bytes memory sig = _sig(seed, lenSeed);
        try reg.revoke(id, version, sig) returns (uint64 index) {
            require(index == appended, "index");
            appended += 1;
            modelHeadValue = modelHead(modelHeadValue, id, version, bytes32(0), sig);
        } catch {
            require(version == 0 || sig.length == 0 || sig.length > 4096, "spurious revert");
            reverted += 1;
        }
    }
}

contract InvariantTest is TestBase {
    CairnKeyRegistry internal reg;
    Handler internal handler;

    function setUp() public {
        reg = new CairnKeyRegistry();
        handler = new Handler(reg);
    }

    /// Foundry reads this to pick the fuzzed contract (forge-std's StdInvariant
    /// convention, declared here without the library).
    function targetContracts() public view returns (address[] memory t) {
        t = new address[](1);
        t[0] = address(handler);
    }

    function invariant_countIsSuccessfulAppends() public view {
        (uint64 count,) = reg.checkpoint();
        assertEq(count, handler.appended(), "count");
    }

    function invariant_headIsModelChain() public view {
        (, bytes32 head) = reg.checkpoint();
        assertEq(head, handler.modelHeadValue(), "head");
    }

    function invariant_holdsNoEther() public view {
        assertEq(address(reg).balance, 0, "balance");
    }
}
