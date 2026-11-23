// SPDX-License-Identifier: Apache-2.0 OR MIT
pragma solidity 0.8.38;

/// The few Foundry cheatcodes these tests use, declared here so the project needs no
/// library (no forge-std submodule, no extra dependency).
interface Vm {
    struct Log {
        bytes32[] topics;
        bytes data;
        address emitter;
    }

    function assume(bool condition) external pure;
    function prank(address msgSender) external;
    function deal(address account, uint256 newBalance) external;
    function expectRevert(bytes calldata revertData) external;
    function recordLogs() external;
    function getRecordedLogs() external returns (Log[] memory logs);
    function readFile(string calldata path) external view returns (string memory data);
    function parseJsonBytes(string calldata json, string calldata key) external pure returns (bytes memory);
    function parseJsonBytes32(string calldata json, string calldata key) external pure returns (bytes32);
    function parseJsonUint(string calldata json, string calldata key) external pure returns (uint256);
    function envOr(string calldata name, uint256 defaultValue) external view returns (uint256 value);
}

/// Assertions and helpers. A failed assertion reverts, which fails the test.
abstract contract TestBase {
    /// The cheatcode address, derived as Foundry defines it rather than typed in.
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    /// Foundry prints these (ds-test convention) with -vv.
    event log_named_uint(string key, uint256 val);

    /// Independent restatement of the contract's head step (same bytes as
    /// crates/cairn-registry `next_head`).
    function modelHead(bytes32 head, bytes32 identity, uint64 version, bytes32 bundleHash, bytes memory sig)
        internal
        pure
        returns (bytes32)
    {
        return sha256(abi.encodePacked(bytes("cairn/registry/v1/head"), head, identity, version, bundleHash, sig));
    }

    function assertTrue(bool c, string memory why) internal pure {
        require(c, why);
    }

    function assertEq(uint256 a, uint256 b, string memory why) internal pure {
        require(a == b, why);
    }

    function assertEq(bytes32 a, bytes32 b, string memory why) internal pure {
        require(a == b, why);
    }

    function assertEq(bytes memory a, bytes memory b, string memory why) internal pure {
        require(keccak256(a) == keccak256(b), why);
    }

    /// Maps `x` into [lo, hi] (inclusive) without reverting.
    function bound(uint256 x, uint256 lo, uint256 hi) internal pure returns (uint256) {
        require(lo <= hi, "bound: lo > hi");
        if (lo == 0 && hi == type(uint256).max) return x;
        return lo + (x % (hi - lo + 1));
    }

    /// Deterministic pseudo-random bytes of length `n` from `seed`.
    function bytesFrom(uint256 seed, uint256 n) internal pure returns (bytes memory out) {
        out = new bytes(n);
        bytes32 block_;
        for (uint256 i = 0; i < n; i++) {
            if (i % 32 == 0) block_ = keccak256(abi.encode(seed, i));
            out[i] = block_[i % 32];
        }
    }
}
