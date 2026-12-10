Reviewed clientconn.go connect, updateAddrs, resetTransportAndUnlock, tryAllAddrs, createTransport, tearDown, and all textual resetTransport references. Both call sites hold ac.mu. The canceled-context return unlocks; the normal path sets Connecting while locked and unlocks before connection attempts. The later retry and success paths retain their prior lock balance.

Checked the address-update goroutine handoff against deferred GracefulClose, its synchronous onClose callback, and the serializer queue. The new goroutine releases ac.mu before dialing. State notifications enqueue callbacks without waiting for their execution, so the deferred close can proceed after that unlock. Old connection callbacks see the canceled old context.

No plan argument or PR plan link was supplied. No docs/plans files are tracked, and review-head supplies no useful plan-discovery keywords. No plan was inferred.

Independent in-process adversarial review returned no findings. Cross-model review was unavailable under the explicit offline, single-model policy.
