//! Convert only the special-occurrence portion of a native project into Core
//! inputs. Preserved dormant/unverified data remains in the project; it is
//! not interpreted as active equipment or silently restored here.
use crate::{
    io::project_json::{BuildDetails, StoredEquipment, StoredId},
    special::{
        CharacterExtras, DetachedAttachmentSelection, LegacyAttachmentSelection, PetSelection,
        SharedCostumeSlot, SlotEnchantSelection,
    },
};
use crate::{Equipment, Id, ItemId};
use std::num::NonZeroU64;

fn official(id: &StoredId) -> Result<NonZeroU64, String> {
    match id {
        StoredId::Official(id) => NonZeroU64::new(*id).ok_or_else(|| "zero item ID".into()),
        StoredId::Custom(_) => Err("unregistered custom item ID".into()),
    }
}

impl TryFrom<&BuildDetails> for CharacterExtras {
    type Error = String;
    fn try_from(details: &BuildDetails) -> Result<Self, Self::Error> {
        Ok(Self {
            selected_buff_levels: details.selected_buff_levels.clone(),
            placement_mode: Default::default(),
            pet: details
                .pet
                .as_ref()
                .map(|p| -> Result<_, String> {
                    Ok(PetSelection {
                        item: official(&p.item)?,
                        intimacy: p.intimacy,
                    })
                })
                .transpose()?,
            slot_enchants: details
                .slot_enchants
                .iter()
                .map(|entry| {
                    Ok(SlotEnchantSelection {
                        slot: entry.slot,
                        socket: entry.socket,
                        item: official(&entry.item)?,
                    })
                })
                .collect::<Result<_, String>>()?,
            detached_attachments: details
                .detached_attachments
                .iter()
                .map(|entry| {
                    Ok(DetachedAttachmentSelection {
                        slot: entry.slot,
                        socket: entry.socket,
                        item: official(&entry.item)?,
                        kind: entry.kind,
                    })
                })
                .collect::<Result<_, String>>()?,
            confirmed_legacy_attachments: details
                .confirmed_legacy_attachments
                .iter()
                .map(|entry| {
                    if !(entry.source == "user_confirmed_legacy"
                        || (entry.source
                            == super::legacy_attachment_evidence::COSTUME_VISUAL_SOURCE
                            && entry.ledger_id == crate::special::COSTUME_VISUAL_LEDGER
                            && entry.program_status == "missing"))
                        || !matches!(entry.program_status.as_str(), "present" | "missing")
                    {
                        return Err("invalid confirmed attachment provenance".into());
                    }
                    Ok(LegacyAttachmentSelection {
                        slot: entry.slot,
                        socket: entry.socket,
                        host: official(&entry.host)?,
                        item: official(&entry.item)?,
                        ledger_id: entry.ledger_id.clone(),
                    })
                })
                .collect::<Result<_, String>>()?,
            shared_costume_slots: details
                .shared_occupancy
                .iter()
                .map(|entry| {
                    Ok(SharedCostumeSlot {
                        anchor: entry.anchor_slot,
                        occupied: entry.occupied_slot,
                        item: official(&entry.item)?,
                    })
                })
                .collect::<Result<_, String>>()?,
        })
    }
}

/// Existing v3 IDs convert without name lookup; this is deliberately not a
/// substitute for RuntimeCatalog's actual equipment validation.
impl TryFrom<&StoredEquipment> for Equipment {
    type Error = String;
    fn try_from(piece: &StoredEquipment) -> Result<Self, Self::Error> {
        let item = |id: &StoredId| official(id).map(|id| ItemId(Id::Official(id)));
        let attachments = |ids: &[Option<StoredId>]| {
            ids.iter()
                .map(|id| id.as_ref().map(item).transpose())
                .collect::<Result<Vec<_>, String>>()
        };
        Ok(Self {
            slot: piece.slot,
            item: item(&piece.item)?,
            refine: piece.refine,
            grade: piece.grade,
            cards: attachments(&piece.cards)?,
            enchants: attachments(&piece.enchants)?,
        })
    }
}
