---------------------------- MODULE SnapshotRestore ----------------------------
EXTENDS Naturals, FiniteSets

CONSTANTS Actors, Items, UseLock, TrackAbsent, CheckFinishedMarker, MaxRestores, MaxCrashes

PublicStates == {"Idle", "BackingUp", "Installing", "Finishing", "Verified", "Interrupted", "RollingBack", "RolledBack"}

Values == {"orig", "snap", "none"}
PcStates == {"Idle", "Backup", "Install", "Finish", "Clean", "RollingBack", "RecoverMark", "RecoverClean"}
NoItem == [i \in Items |-> "none"]

VARIABLES pubState, orig, target, live, lock, backupState, backup, staged, absent, displaced, pc,
          backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft,
          restorePhase, completedRestores

vars == <<pubState, orig, target, live, lock, backupState, backup, staged, absent, displaced, pc, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

Init ==
    /\ orig \in { [i \in Items |-> IF i = "app" THEN "orig" ELSE l] : l \in {"orig", "none"} }
    /\ target \in { [i \in Items |-> IF i = "app" THEN "snap" ELSE t] : t \in {"snap", "none"} }
    /\ live = orig
    /\ pubState = "Idle"
    /\ lock = "none"
    /\ backupState = "none"
    /\ backup = NoItem
    /\ staged = NoItem
    /\ absent = {}
    /\ displaced = NoItem
    /\ pc = [a \in Actors |-> "Idle"]
    /\ backupChecked = {}
    /\ rollbackItems = {}
    /\ rollbackStage = [a \in Actors |-> "pick"]
    /\ curItem = [a \in Actors |-> "none"]
    /\ opsLeft = MaxRestores
    /\ crashesLeft = MaxCrashes
    /\ restorePhase = "none"
    /\ completedRestores = 0

AllIdle == \A a \in Actors : pc[a] = "Idle"
CanTake == UseLock => lock = "none"
Take(a) == lock' = IF UseLock THEN a ELSE "none"

\* src: tools/studio/src/snapshot.rs:384
\* src: tools/studio/src/snapshot.rs:390 (.restore.lock 잠금)
\* src: tools/studio/src/snapshot.rs:416 (.restore-backup 과 .staged 준비)
BeginRestore(a) ==
    /\ pubState = "Idle"
    /\ CanTake
    /\ backupState = "none"
    /\ opsLeft > 0
    /\ Take(a)
    /\ pubState' = "BackingUp"
    /\ backupState' = "backup"
    /\ staged' = target
    /\ backup' = NoItem
    /\ absent' = {}
    /\ displaced' = NoItem
    /\ backupChecked' = {}
    /\ pc' = [pc EXCEPT ![a] = "Backup"]
    /\ restorePhase' = "restore"
    /\ opsLeft' = opsLeft - 1
    /\ UNCHANGED <<orig, target,live, rollbackItems, rollbackStage, curItem, crashesLeft, completedRestores>>

\* src: tools/studio/src/snapshot.rs:435
BackupStep(a) ==
    /\ pc[a] = "Backup"
    /\ \E i \in Items \ backupChecked :
        /\ IF live[i] # "none"
              THEN /\ backup' = [backup EXCEPT ![i] = live[i]]
                   /\ live' = [live EXCEPT ![i] = "none"]
                   /\ UNCHANGED absent
              ELSE /\ absent' = IF TrackAbsent THEN absent \cup {i} ELSE absent
                   /\ UNCHANGED <<backup, live>>
        /\ backupChecked' = backupChecked \cup {i}
    /\ pubState' = "BackingUp"
    /\ UNCHANGED <<orig, target,lock, backupState, staged, displaced, pc, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:444
FinishBackupLoop(a) ==
    /\ pc[a] = "Backup"
    /\ backupChecked = Items
    /\ pc' = [pc EXCEPT ![a] = "Install"]
    /\ pubState' = "Installing"
    /\ UNCHANGED <<orig, target,live, lock, backupState, backup, staged, absent, displaced, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:445
InstallStep(a) ==
    /\ pc[a] = "Install"
    /\ \E i \in Items :
        /\ staged[i] # "none"
        /\ live' = [live EXCEPT ![i] = staged[i]]
        /\ staged' = [staged EXCEPT ![i] = "none"]
    /\ pubState' = "Installing"
    /\ UNCHANGED <<orig, target,lock, backupState, backup, absent, displaced, pc, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:450
FinishInstallLoop(a) ==
    /\ pc[a] = "Install"
    /\ \A i \in Items : staged[i] = "none"
    /\ pc' = [pc EXCEPT ![a] = "Finish"]
    /\ pubState' = "Finishing"
    /\ UNCHANGED <<orig, target,live, lock, backupState, backup, staged, absent, displaced, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:379 (.restore-backup 을 .restore-finished 로 이름 바꿈)
MarkFinished(a) ==
    /\ pc[a] = "Finish"
    /\ backupState = "backup"
    /\ backupState' = "finished"
    /\ pc' = [pc EXCEPT ![a] = "Clean"]
    /\ pubState' = "Finishing"
    /\ UNCHANGED <<orig, target,live, lock, backup, staged, absent, displaced, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:380 (.restore-finished 삭제와 잠금 해제)
CleanFinished(a) ==
    /\ pc[a] = "Clean"
    /\ backupState' = "none"
    /\ backup' = NoItem
    /\ absent' = {}
    /\ displaced' = NoItem
    /\ pc' = [pc EXCEPT ![a] = "Idle"]
    /\ lock' = "none"
    /\ pubState' = "Verified"
    /\ restorePhase' = "none"
    /\ completedRestores' = completedRestores + 1
    /\ UNCHANGED <<orig, target,live, staged, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft>>

\* src: tools/studio/src/snapshot.rs:453 (복원 중 실패 시 중단 없이 즉시 rollback 진입)
RestoreErrorRollback(a) ==
    /\ pc[a] \in {"Backup", "Install"}
    /\ pc' = [pc EXCEPT ![a] = "RollingBack"]
    /\ pubState' = "RollingBack"
    /\ rollbackItems' = {}
    /\ rollbackStage' = [rollbackStage EXCEPT ![a] = "pick"]
    /\ curItem' = [curItem EXCEPT ![a] = "none"]
    /\ restorePhase' = "rollback"
    /\ UNCHANGED <<orig, target, live, lock, backupState, backup, staged, absent, displaced, backupChecked, opsLeft, crashesLeft, completedRestores>>

\* src: tools/studio/src/snapshot.rs:238 (프로세스가 끝나면 운영체제가 파일 잠금을 푼다)
Crash(a) ==
    /\ pc[a] # "Idle"
    /\ crashesLeft > 0
    /\ pc' = [pc EXCEPT ![a] = "Idle"]
    /\ lock' = "none"
    /\ rollbackStage' = [rollbackStage EXCEPT ![a] = "pick"]
    /\ curItem' = [curItem EXCEPT ![a] = "none"]
    /\ crashesLeft' = crashesLeft - 1
    /\ pubState' = "Interrupted"
    /\ UNCHANGED <<orig, target,live, backupState, backup, staged, absent, displaced, backupChecked, rollbackItems, opsLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:256 (시작 시 recover_interrupted_restore)
\* src: tools/studio/src/snapshot.rs:270 (recover_locked, create 와 restore 도 먼저 부른다)
\* src: tools/studio/src/snapshot.rs:272 (.restore-finished 가 있으면 되돌리지 않고 지운다)
BeginRecover(a) ==
    /\ pc[a] = "Idle"
    /\ CanTake
    /\ backupState \in {"backup", "finished"}
    /\ Take(a)
    /\ IF backupState = "finished" /\ CheckFinishedMarker
          THEN /\ pc' = [pc EXCEPT ![a] = "RecoverClean"]
               /\ pubState' = IF restorePhase = "rollback" THEN "RollingBack" ELSE "Finishing"
               /\ UNCHANGED <<rollbackItems, restorePhase>>
          ELSE /\ pc' = [pc EXCEPT ![a] = "RollingBack"]
               /\ pubState' = "RollingBack"
               /\ rollbackItems' = {}
               /\ restorePhase' = IF backupState = "backup" THEN "rollback" ELSE restorePhase
    /\ UNCHANGED <<orig, target,live, backupState, backup, staged, absent, displaced, backupChecked, rollbackStage, curItem, opsLeft, crashesLeft, completedRestores>>

\* src: tools/studio/src/snapshot.rs:356 (백업도 부재 기록도 없으면 건너뛰고, 있으면 현재 항목을 .displaced 로 옮김)
RollbackSkipOrDisplace(a) ==
    /\ pc[a] = "RollingBack"
    /\ rollbackStage[a] = "pick"
    /\ \E i \in Items \ rollbackItems :
        /\ curItem' = [curItem EXCEPT ![a] = i]
        /\ IF backup[i] = "none" /\ i \notin absent
              THEN /\ rollbackItems' = rollbackItems \cup {i}
                   /\ UNCHANGED <<live, displaced, rollbackStage>>
              ELSE /\ rollbackStage' = [rollbackStage EXCEPT ![a] = "put"]
                   /\ live' = [live EXCEPT ![i] = "none"]
                   /\ displaced' = IF live[i] # "none" THEN [displaced EXCEPT ![i] = live[i]] ELSE displaced
                   /\ UNCHANGED rollbackItems
    /\ pubState' = "RollingBack"
    /\ UNCHANGED <<orig, target,lock, backupState, backup, staged, absent, pc, backupChecked, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:368 (백업한 원본을 제자리로 옮김)
RollbackPutBackup(a) ==
    /\ pc[a] = "RollingBack"
    /\ rollbackStage[a] = "put"
    /\ LET i == curItem[a] IN
        /\ live' = IF backup[i] # "none" THEN [live EXCEPT ![i] = backup[i]] ELSE live
        /\ backup' = [backup EXCEPT ![i] = "none"]
        /\ rollbackItems' = rollbackItems \cup {i}
    /\ rollbackStage' = [rollbackStage EXCEPT ![a] = "pick"]
    /\ pubState' = "RollingBack"
    /\ UNCHANGED <<orig, target,lock, backupState, staged, absent, displaced, pc, backupChecked, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:374
RollbackLoopDone(a) ==
    /\ pc[a] = "RollingBack"
    /\ rollbackStage[a] = "pick"
    /\ rollbackItems = Items
    /\ pc' = [pc EXCEPT ![a] = "RecoverMark"]
    /\ pubState' = "RollingBack"
    /\ UNCHANGED <<orig, target,live, lock, backupState, backup, staged, absent, displaced, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:293 (복구 뒤 finish_restore 가 .restore-finished 로 이름 바꿈)
RecoverMarkFinished(a) ==
    /\ pc[a] = "RecoverMark"
    /\ backupState' = "finished"
    /\ pc' = [pc EXCEPT ![a] = "RecoverClean"]
    /\ pubState' = "RollingBack"
    /\ UNCHANGED <<orig, target,live, lock, backup, staged, absent, displaced, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: tools/studio/src/snapshot.rs:273 (.restore-finished 삭제)
\* src: tools/studio/src/snapshot.rs:380
RecoverCleanFinished(a) ==
    /\ pc[a] = "RecoverClean"
    /\ backupState' = "none"
    /\ backup' = NoItem
    /\ staged' = NoItem
    /\ absent' = {}
    /\ displaced' = NoItem
    /\ pc' = [pc EXCEPT ![a] = "Idle"]
    /\ lock' = "none"
    /\ pubState' = IF restorePhase = "rollback" THEN "RolledBack" ELSE "Verified"
    /\ completedRestores' = IF restorePhase = "restore" THEN completedRestores + 1 ELSE completedRestores
    /\ restorePhase' = "none"
    /\ UNCHANGED <<orig, target,live, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft>>

\* src: tools/studio/src/snapshot.rs:233 (FileLock 의 drop 으로 잠금이 풀린 뒤 다음 작업을 기다림)
AckOutcome ==
    /\ pubState \in {"Verified", "RolledBack"}
    /\ AllIdle
    /\ lock = "none"
    /\ backupState = "none"
    /\ pubState' = "Idle"
    /\ UNCHANGED <<orig, target,live, lock, backupState, backup, staged, absent, displaced, pc, backupChecked, rollbackItems, rollbackStage, curItem, opsLeft, crashesLeft, restorePhase, completedRestores>>

\* src: 모델 전용 (복원 횟수를 다 쓴 뒤 교착 없이 멈추게 하는 정지 단계)
Done ==
    /\ AllIdle
    /\ lock = "none"
    /\ backupState = "none"
    /\ opsLeft = 0
    /\ pubState = "Idle"
    /\ UNCHANGED vars

Next ==
    \/ \E a \in Actors :
        \/ BeginRestore(a)
        \/ BackupStep(a)
        \/ FinishBackupLoop(a)
        \/ InstallStep(a)
        \/ FinishInstallLoop(a)
        \/ MarkFinished(a)
        \/ CleanFinished(a)
        \/ RestoreErrorRollback(a)
        \/ Crash(a)
        \/ BeginRecover(a)
        \/ RollbackSkipOrDisplace(a)
        \/ RollbackPutBackup(a)
        \/ RollbackLoopDone(a)
        \/ RecoverMarkFinished(a)
        \/ RecoverCleanFinished(a)
    \/ AckOutcome
    \/ Done

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ pubState \in PublicStates
    /\ orig \in [Items -> {"orig", "none"}]
    /\ target \in [Items -> {"snap", "none"}]
    /\ live \in [Items -> Values]
    /\ lock \in Actors \cup {"none"}
    /\ backupState \in {"none", "backup", "finished"}
    /\ backup \in [Items -> Values]
    /\ staged \in [Items -> Values]
    /\ absent \subseteq Items
    /\ displaced \in [Items -> Values]
    /\ pc \in [Actors -> PcStates]
    /\ backupChecked \subseteq Items
    /\ rollbackItems \subseteq Items
    /\ rollbackStage \in [Actors -> {"pick", "put"}]
    /\ curItem \in [Actors -> Items \cup {"none"}]
    /\ opsLeft \in 0..MaxRestores
    /\ crashesLeft \in 0..MaxCrashes
    /\ restorePhase \in {"none", "restore", "rollback"}
    /\ completedRestores \in 0..MaxRestores

MutualExclusion ==
    /\ Cardinality({a \in Actors : pc[a] # "Idle"}) <= 1
    /\ (UseLock => \A a \in Actors : pc[a] # "Idle" => lock = a)

QuiescentConsistency ==
    (AllIdle /\ lock = "none" /\ backupState = "none") => (live = orig \/ live = target)

FinishedBackupDoesNotRollback ==
    (restorePhase = "restore" /\ backupState = "finished") =>
        (live = target /\ ~(\E a \in Actors : pc[a] = "RollingBack"))

NoDataLoss ==
    (restorePhase = "restore" /\ backupState = "backup") =>
        \A i \in Items :
            /\ (orig[i] # "none" => (live[i] = orig[i] \/ backup[i] = orig[i]))
            /\ (target[i] # "none" => (staged[i] = target[i] \/ live[i] = target[i]))

SanityNeverCompletes == ~(pubState = "Verified" /\ live = target /\ backupState = "none")

=============================================================================
