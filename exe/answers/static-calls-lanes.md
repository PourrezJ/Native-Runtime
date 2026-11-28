# Census rows that are ours but untested, by lane (lane X, X-708; from answers/static-calls.tsv)

Runtime interfaces are keyed by the forwarder's own pair (interface GUID), with the name ANSWERS.tsv gives. Columns: interface, slot, our function, static call sites, seen in a native run.

## Lane A: 75 rows

| interface | slot | ours | sites | native run |
|---|---|---|---|---|
| acphal object | 0 | hal_first | 2 | y |
| acphal object | 2 | hal_third | 8 | y |
| acphal object | 5 | hal_release | 2 | n |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 3 | duplicate | 3 | y |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 9 | get_local_id | 2 | y |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 10 | find_by_local_id | 1 | n |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 13 | is_guest | 1 | y |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 14 | get_state | 2 | n |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 19 | age_group | 1 | y |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 20 | check_privilege | 1 | y |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 21 | resolve_privilege_async | 1 | n |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 22 | resolve_privilege_result | 1 | n |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 25 | token_result | 2 | n |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 33 | register_change | 1 | y |
| rt:01acd177-91f9-4763-a38e-ccbb55ce32e0 XUser | 34 | unregister_change | 2 | n |
| rt:073b7dcb-1fcf-4030-94be-e3c9eb623428 XTaskQueue / XAsync / XThread | 5 | cancel | 2 | n |
| rt:073b7dcb-1fcf-4030-94be-e3c9eb623428 XTaskQueue / XAsync / XThread | 15 | duplicate | 15 | y |
| rt:073b7dcb-1fcf-4030-94be-e3c9eb623428 XTaskQueue / XAsync / XThread | 29 | ensure | 58 | y |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 4 | is_packaged | 2 | y |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 5 | create_monitor | 2 | y |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 9 | register_progress | 3 | y |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 14 | chunks_noop | 1 | n |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 16 | install_chunks_async | 1 | n |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 17 | install_chunks_result | 1 | n |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 18 | estimate_download | 2 | n |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 19 | chunks_noop | 1 | n |
| rt:0b9d556e-ab70-43f4-baa0-9999ac4cb040 XPackage | 34 | uninstall_package | 1 | n |
| rt:1b339674-328d-4283-a200-3171f18d3639 game accessibility / application | 4 | handle_open | 1 | n |
| rt:1b339674-328d-4283-a200-3171f18d3639 game accessibility / application | 5 | handle_close | 1 | n |
| rt:1bfff3af-f14a-40a3-8e35-9ada906593f9 XGameSave | 4 | initialize_async | 1 | y |
| rt:1bfff3af-f14a-40a3-8e35-9ada906593f9 XGameSave | 5 | initialize_result | 1 | y |
| rt:1bfff3af-f14a-40a3-8e35-9ada906593f9 XGameSave | 13 | container_info | 1 | y |
| rt:1bfff3af-f14a-40a3-8e35-9ada906593f9 XGameSave | 19 | enumerate_blobs | 1 | y |
| rt:2d42fea5-e71d-4b76-97cd-c50afbb3ae5d XStore, later additions | 71 | license_for_durables_async | 2 | y |
| rt:2d42fea5-e71d-4b76-97cd-c50afbb3ae5d XStore, later additions | 72 | license_for_durables_result | 2 | y |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 4 | close_context | 5 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 15 | enumerate_products | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 17 | next_page_async | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 19 | close_handle | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 20 | license_for_package_async | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 21 | license_for_package_result | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 22 | license_valid | 3 | y |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 23 | close_handle | 3 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 33 | consumable_balance_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 34 | consumable_balance_result | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 35 | report_fulfilment_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 37 | collections_id_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 38 | id_size | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 39 | collections_id_result | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 40 | purchase_id_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 41 | id_size | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 42 | purchase_id_result | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 49 | purchase_ui_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 53 | redeem_ui_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 57 | updates_result | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 60 | install_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 61 | install_updates_result | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 62 | install_async | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 63 | install_count | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 64 | install_result | 1 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 65 | package_identifier | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 66 | register | 2 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 67 | unregister | 3 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 68 | register | 2 | y |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 69 | unregister | 4 | n |
| rt:b09d803c-2414-4a05-82c6-66dfdc9e9a44 XStore | 75 | product_page_ui_async | 1 | n |
| rt:bbfbdcc7-bfe7-409b-a5ca-edf054960b4d XGameEvent | 3 | game_event | 1 | y |
| rt:bf2346b2-39af-4658-b5ea-44713c7e83b3 XNetworking | 4 | udp_port_async | 1 | n |
| rt:bf2346b2-39af-4658-b5ea-44713c7e83b3 XNetworking | 5 | udp_port_result | 1 | n |
| rt:bf2346b2-39af-4658-b5ea-44713c7e83b3 XNetworking | 14 | verify_certificates | 1 | n |
| rt:bf2346b2-39af-4658-b5ea-44713c7e83b3 XNetworking | 15 | connectivity_hint | 3 | y |
| rt:bf2346b2-39af-4658-b5ea-44713c7e83b3 XNetworking | 16 | register_change | 1 | n |
| rt:bf2346b2-39af-4658-b5ea-44713c7e83b3 XNetworking | 17 | unregister_change | 1 | n |
| rt:d722b373-8c4d-4692-9e51-d6ad9b37aa7d XSpeechSynthesizer | 11 | set_default_voice | 1 | n |
| rt:d722b373-8c4d-4692-9e51-d6ad9b37aa7d XSpeechSynthesizer | 21 | stream_from_ssml | 1 | n |

## Lane C: 6 rows

| interface | slot | ours | sites | native run |
|---|---|---|---|---|
| D3D12CommandQueue_Function_Table | 2 | (IUnknown/IObject common) | 6 | n |
| D3D12CommandSignature_Function_Table | 2 | (IUnknown/IObject common) | 5 | n |
| D3D12DescriptorHeap_Function_Table | 2 | (IUnknown/IObject common) | 4 | n |
| D3D12Device11_Function_Table | 0 | (IUnknown/IObject common) | 1 | y |
| D3D12Device11_Function_Table | 2 | (IUnknown/IObject common) | 3 | n |
| D3D12Fence_Function_Table | 2 | (IUnknown/IObject common) | 5 | n |

## Lane E: 1 rows

| interface | slot | ours | sites | native run |
|---|---|---|---|---|
| XGTextureAddressComputer | 10 | tiling | 1 | y |

## Lane F: 3 rows

| interface | slot | ours | sites | native run |
|---|---|---|---|---|
| xboxbvhbuilder.dll | ??0XboxBvhBuilder@@QEAA@PEAUID3D12Device11@@_N@Z | ctor | 1 | y |
| xboxbvhbuilder.dll | ?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList6@@IPEBUD3D12XBOX_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_BATCHED_DESC2@@@Z | build_batched | 10 | n |
| xboxbvhbuilder.dll | ?Set64BitMortonCodes@XboxBvhBuilder@@QEAAX_N@Z | morton64 | 8 | y |

## Stop (no answer of ours): 1

- acphal object slot 1, 1 site(s)

## Not in the file: DirectStorage queue and status methods
The sweep cannot type the batch object's queue (+0x18) and status array (+0x30). X-707 reads them by hand: queue slot 3 EnqueueRequest, slot 4 EnqueueStatus, slot 6 Submit; status slot 3 IsComplete. All four are ours (stream dstorage) and in its sequence test.
