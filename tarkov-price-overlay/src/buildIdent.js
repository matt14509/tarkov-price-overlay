import { rustUi } from "./WasmPanel.js";
export const buildProofFor = (id) => rustUi().build_proof_for(id);
export const setPartyIdent = (id, version, proof) => rustUi().set_party_ident(id, version, proof);
export const partyIdentQuery = () => rustUi().party_ident_query();
