use serde::{Deserialize, Serialize};

use crate::auth::model::UserRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "allocation:view_own")]
    AllocationViewOwn,
    #[serde(rename = "allocation:view_all")]
    AllocationViewAll,
    #[serde(rename = "allocation:create_direct_topup")]
    AllocationCreateDirectTopup,
    #[serde(rename = "allocation:create_advance")]
    AllocationCreateAdvance,
    #[serde(rename = "allocation:create_reimbursement")]
    AllocationCreateReimbursement,
    #[serde(rename = "allocation:revise")]
    AllocationRevise,
    #[serde(rename = "allocation:request_revision")]
    AllocationRequestRevision,
    #[serde(rename = "allocation:approve_standard")]
    AllocationApproveStandard,
    #[serde(rename = "allocation:approve_hrd")]
    AllocationApproveHrd,
    #[serde(rename = "allocation:escalate_hrd")]
    AllocationEscalateHrd,
    #[serde(rename = "allocation:acknowledge_hrd")]
    AllocationAcknowledgeHrd,
    #[serde(rename = "allocation:disburse")]
    AllocationDisburse,
    #[serde(rename = "allocation:handover_cash")]
    AllocationHandoverCash,
    #[serde(rename = "transaction:create")]
    TransactionCreate,
    #[serde(rename = "transaction:update")]
    TransactionUpdate,
    #[serde(rename = "transaction:verify")]
    TransactionVerify,
    #[serde(rename = "receipt:upload_purchase")]
    ReceiptUploadPurchase,
    #[serde(rename = "receipt:upload_transfer_proof")]
    ReceiptUploadTransferProof,
    #[serde(rename = "receipt:upload_damage_photo")]
    ReceiptUploadDamagePhoto,
    #[serde(rename = "user:directory")]
    UserDirectory,
    #[serde(rename = "user:manage")]
    UserManage,
}

const OB_PERMISSIONS: &[Permission] = &[
    Permission::AllocationViewOwn,
    Permission::AllocationCreateAdvance,
    Permission::AllocationCreateReimbursement,
    Permission::AllocationRevise,
    Permission::TransactionCreate,
    Permission::TransactionUpdate,
    Permission::ReceiptUploadPurchase,
    Permission::ReceiptUploadDamagePhoto,
    Permission::UserDirectory,
];

const CUSTODIAN_PERMISSIONS: &[Permission] = &[
    Permission::AllocationViewOwn,
    Permission::AllocationCreateReimbursement,
    Permission::AllocationRevise,
    Permission::AllocationHandoverCash,
    Permission::TransactionCreate,
    Permission::TransactionUpdate,
    Permission::ReceiptUploadPurchase,
    Permission::ReceiptUploadDamagePhoto,
    Permission::UserDirectory,
];

const HRD_PERMISSIONS: &[Permission] = &[
    Permission::AllocationViewAll,
    Permission::AllocationRequestRevision,
    Permission::AllocationApproveStandard,
    Permission::AllocationApproveHrd,
    Permission::AllocationAcknowledgeHrd,
    Permission::UserDirectory,
];

const FINANCE_PERMISSIONS: &[Permission] = &[
    Permission::AllocationViewAll,
    Permission::AllocationCreateDirectTopup,
    Permission::AllocationRequestRevision,
    Permission::AllocationApproveStandard,
    Permission::AllocationEscalateHrd,
    Permission::AllocationDisburse,
    Permission::TransactionCreate,
    Permission::TransactionUpdate,
    Permission::TransactionVerify,
    Permission::ReceiptUploadPurchase,
    Permission::ReceiptUploadTransferProof,
    Permission::ReceiptUploadDamagePhoto,
    Permission::UserDirectory,
];

const ADMIN_PERMISSIONS: &[Permission] = &[
    Permission::AllocationViewAll,
    Permission::AllocationCreateDirectTopup,
    Permission::AllocationCreateAdvance,
    Permission::AllocationCreateReimbursement,
    Permission::AllocationRevise,
    Permission::AllocationRequestRevision,
    Permission::AllocationApproveStandard,
    Permission::AllocationApproveHrd,
    Permission::AllocationEscalateHrd,
    Permission::AllocationAcknowledgeHrd,
    Permission::AllocationDisburse,
    Permission::AllocationHandoverCash,
    Permission::TransactionCreate,
    Permission::TransactionUpdate,
    Permission::TransactionVerify,
    Permission::ReceiptUploadPurchase,
    Permission::ReceiptUploadTransferProof,
    Permission::ReceiptUploadDamagePhoto,
    Permission::UserDirectory,
    Permission::UserManage,
];

impl UserRole {
    #[must_use]
    pub const fn permissions(self) -> &'static [Permission] {
        match self {
            Self::Ob => OB_PERMISSIONS,
            Self::Custodian => CUSTODIAN_PERMISSIONS,
            Self::Hrd => HRD_PERMISSIONS,
            Self::Finance => FINANCE_PERMISSIONS,
            Self::Admin => ADMIN_PERMISSIONS,
        }
    }

    #[must_use]
    pub fn has_permission(self, permission: Permission) -> bool {
        self.permissions().contains(&permission)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_role_permission_boundaries() {
        assert!(UserRole::Finance.has_permission(Permission::AllocationDisburse));
        assert!(!UserRole::Finance.has_permission(Permission::AllocationApproveHrd));
        assert!(!UserRole::Finance.has_permission(Permission::UserManage));

        assert!(UserRole::Hrd.has_permission(Permission::AllocationApproveHrd));
        assert!(!UserRole::Hrd.has_permission(Permission::AllocationDisburse));

        assert!(UserRole::Custodian.has_permission(Permission::AllocationHandoverCash));
        assert!(!UserRole::Custodian.has_permission(Permission::AllocationDisburse));

        assert!(UserRole::Ob.has_permission(Permission::AllocationCreateAdvance));
        assert!(!UserRole::Ob.has_permission(Permission::AllocationViewAll));

        assert!(UserRole::Admin.has_permission(Permission::UserManage));
    }
}