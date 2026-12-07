import type {
  DragSourceProps,
  DropTargetProps,
} from "../../../shared/dragDrop/useAxisDragAndDrop";

const ignore = () => {};

/**
 * Drag props for a tab that never moves on its own: the chat tab follows its
 * run's terminal tab and is not part of the saved tab order.
 */
export const INERT_DRAG_SOURCE: DragSourceProps = Object.freeze({
  draggable: false,
  onDragStart: ignore,
  onDragEnd: ignore,
});

export const INERT_DROP_TARGET: DropTargetProps = Object.freeze({
  ref: ignore,
  onDragOver: ignore,
  onDragLeave: ignore,
  onDrop: ignore,
});
