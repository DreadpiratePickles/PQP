// SPDX-License-Identifier: Apache-2.0 OR MIT
pragma solidity 0.8.38;

/// @title CairnKeyRegistry
/// @notice UNAUDITED. NEVER DEPLOYED. LOCAL ANVIL ONLY. NOT FOR PRODUCTION.
/// An append-only log of key-bundle entries for Cairn identities, with a rolling head
/// and a count as the checkpoint. EVM-generic; no chain is chosen.
///
/// The contract verifies no signature: ML-DSA-65 verification on chain costs far more
/// than the gas target. Anyone may append an entry for any identity. Clients verify
/// every entry off chain (Ed25519 and ML-DSA-65 over a message bound to this chain id
/// and address), ignore entries that do not verify, and take the latest valid version
/// of an identity (crates/cairn-registry). The contract therefore enforces nothing per
/// identity, so nothing per identity can be squatted. Its only duties are: append, never
/// modify or delete, and keep `head = sha256(HEAD_LABEL || head || entry)` and `count`
/// so that a split view shows as one count with two heads.
///
/// No owner, no admin, no upgrade, no payable function, no external call except the
/// SHA-256 precompile. Decision of 2026-11-23 in stages/00_design/output/decisions.md.
contract CairnKeyRegistry {
    /// SHA-256 domain of the rolling head. Must equal LABEL_HEAD in crates/cairn-registry.
    bytes public constant HEAD_LABEL = "cairn/registry/v1/head";

    /// Largest signature field accepted. A policy bound against oversized junk, not a
    /// cryptographic size; it is above the 64 + 3309 bytes of a real Ed25519 plus
    /// ML-DSA-65 signature (asserted in crates/cairn-registry). Must equal
    /// MAX_SIGNATURE_BYTES there.
    uint256 public constant MAX_SIGNATURE_BYTES = 4096;

    uint64 private _count;
    bytes32 private _head;

    /// One appended entry. `signature` is untrusted: clients verify it.
    /// `bundleHash == 0` is a tombstone (revocation).
    event EntryAppended(
        uint64 indexed index,
        bytes32 indexed identity,
        uint64 version,
        bytes32 bundleHash,
        bytes signature,
        bytes32 head
    );

    error ZeroVersion();
    error ZeroBundleHash();
    error BadSignatureLength(uint256 length);

    /// Appends a key-bundle entry. Reverts on version 0, a zero bundle hash (use
    /// `revoke`) or a signature of 0 or more than MAX_SIGNATURE_BYTES bytes.
    function publish(bytes32 identity, uint64 version, bytes32 bundleHash, bytes calldata signature)
        external
        returns (uint64 index)
    {
        if (bundleHash == bytes32(0)) revert ZeroBundleHash();
        return _append(identity, version, bundleHash, signature);
    }

    /// Appends a tombstone (bundle hash 0). Same checks as `publish`.
    function revoke(bytes32 identity, uint64 version, bytes calldata signature) external returns (uint64 index) {
        return _append(identity, version, bytes32(0), signature);
    }

    /// The checkpoint: number of entries and the head after them.
    function checkpoint() external view returns (uint64 count, bytes32 head) {
        return (_count, _head);
    }

    function _append(bytes32 identity, uint64 version, bytes32 bundleHash, bytes calldata signature)
        private
        returns (uint64 index)
    {
        if (version == 0) revert ZeroVersion();
        uint256 n = signature.length;
        if (n == 0 || n > MAX_SIGNATURE_BYTES) revert BadSignatureLength(n);
        bytes32 newHead = sha256(abi.encodePacked(HEAD_LABEL, _head, identity, version, bundleHash, signature));
        index = _count;
        // Checked arithmetic: reverts rather than wraps at 2^64 entries.
        _count = index + 1;
        _head = newHead;
        emit EntryAppended(index, identity, version, bundleHash, signature, newHead);
    }
}
